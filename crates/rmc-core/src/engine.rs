//! Die Schleife des Kerns: nimmt Aufträge an und verwaltet die Sitzung.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use matrix_sdk::encryption::{BackupDownloadStrategy, EncryptionSettings};
use matrix_sdk::notification_settings::NotificationSettings;
use matrix_sdk::ruma::RoomId;
use matrix_sdk::{Client, Room, SessionChange};
use matrix_sdk_ui::sync_service::{State, SyncService};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::{AbortHandle, JoinSet};

use crate::crypto::{self, Flow};
use crate::room_details::{self, Stale};
use crate::store::{self, Account, Secrets};
use crate::timeline::OpenRoom;
use crate::{
    Command, CoreConfig, CoreEvent, ListDiff, SessionState, SyncState, media, rooms, spaces,
};
use crate::{new_chat, notify, search, update, widgets};

pub(crate) type Events = UnboundedSender<CoreEvent>;

pub(crate) fn emit(events: &Events, event: CoreEvent) {
    // Ohne Empfänger gibt es niemanden, dem man den Fehler melden könnte.
    let _ = events.send(event);
}

pub(crate) fn report(events: &Events, context: &str, error: impl std::fmt::Display) {
    emit(
        events,
        CoreEvent::Error {
            message: format!("{context}: {error}"),
        },
    );
}

/// Alles, was nur während einer Anmeldung existiert.
struct Active {
    client: Client,
    sync: Arc<SyncService>,
    open_rooms: HashMap<String, OpenRoom>,
    verification: Flow,
    notifications: Arc<NotificationSettings>,
    /// Raum, dessen Einstellungen beobachtet werden.
    watched: Option<AbortHandle>,
    /// Weckt die Beobachtung nach eigenen Änderungen.
    stale: Arc<Stale>,
    /// Laufende Personensuche.
    user_search: Option<AbortHandle>,
    widgets: widgets::Sessions,
    /// Hintergrundaufgaben; werden beim Verwerfen abgebrochen.
    tasks: JoinSet<()>,
}

impl Active {
    async fn stop(mut self) -> Client {
        self.tasks.shutdown().await;
        self.widgets = widgets::Sessions::default();
        self.open_rooms.clear();
        self.sync.stop().await;
        self.client
    }
}

pub(crate) async fn run(
    config: CoreConfig,
    mut commands: UnboundedReceiver<Command>,
    events: Events,
) {
    let mut active: Option<Active> = None;
    // Läuft unabhängig von der Sitzung; ein neuer Auftrag ersetzt den alten.
    let mut updating: Option<AbortHandle> = None;
    let (expired_tx, mut expired) = tokio::sync::mpsc::unbounded_channel::<()>();

    loop {
        let command = tokio::select! {
            command = commands.recv() => command,
            Some(()) = expired.recv() => {
                if let Some(session) = active.take() {
                    drop(session.stop().await);
                    if let Err(error) = store::clear(&config.data_dir).await {
                        report(&events, "Lokale Daten nicht gelöscht", error);
                    }
                    report(&events, "Abgemeldet", "das Zugriffstoken ist nicht mehr gültig");
                    sign_out_events(&events);
                }
                continue;
            }
        };

        match command {
            None | Some(Command::Shutdown) => break,
            Some(Command::CheckUpdate { prereleases }) => {
                let task = tokio::spawn(update::check(prereleases, events.clone()));
                if let Some(old) = updating.replace(task.abort_handle()) {
                    old.abort();
                }
            }
            Some(Command::DownloadUpdate(found)) => {
                let directory = config.data_dir.join("updates");
                let task = tokio::spawn(update::download(directory, found, events.clone()));
                if let Some(old) = updating.replace(task.abort_handle()) {
                    old.abort();
                }
            }
            Some(Command::Login {
                homeserver,
                username,
                password,
            }) => {
                if active.is_some() {
                    report(&events, "Anmeldung", "es besteht bereits eine Sitzung");
                    continue;
                }
                emit(&events, CoreEvent::Session(SessionState::LoggingIn));
                let result = async {
                    let client = login(&config, &homeserver, &username, &password).await?;
                    activate(client, &events, &expired_tx).await
                };
                active = finish_sign_in(result.await, "Anmeldung fehlgeschlagen", &events);
            }
            Some(Command::RestoreSession) => {
                if active.is_some() {
                    continue;
                }
                let result = async {
                    match restore(&config).await? {
                        Some(client) => activate(client, &events, &expired_tx).await.map(Some),
                        None => Ok(None),
                    }
                };
                match result.await {
                    Ok(Some(session)) => {
                        active = finish_sign_in(Ok(session), "", &events);
                    }
                    Ok(None) => emit(&events, CoreEvent::Session(SessionState::LoggedOut)),
                    Err(error) => {
                        active =
                            finish_sign_in(Err(error), "Sitzung nicht wiederhergestellt", &events);
                    }
                }
            }
            Some(Command::Logout) => {
                let Some(session) = active.take() else {
                    continue;
                };
                let client = session.stop().await;
                if let Err(error) = client.logout().await {
                    report(&events, "Abmeldung am Server fehlgeschlagen", error);
                }
                drop(client);
                if let Err(error) = store::clear(&config.data_dir).await {
                    report(&events, "Lokale Daten nicht gelöscht", error);
                }
                sign_out_events(&events);
            }
            Some(command) => {
                let Some(session) = active.as_mut() else {
                    report(&events, "Nicht angemeldet", format!("{command:?}"));
                    continue;
                };
                if let Err(error) = room_command(session, command, &events).await {
                    report(&events, "Aktion fehlgeschlagen", format!("{error:#}"));
                }
            }
        }
    }

    if let Some(session) = active {
        session.stop().await;
    }
}

/// Leert die Raumliste der Oberfläche und meldet die Abmeldung.
fn sign_out_events(events: &Events) {
    emit(events, CoreEvent::RoomList(vec![ListDiff::Clear]));
    emit(events, CoreEvent::Session(SessionState::LoggedOut));
}

fn finish_sign_in(result: Result<Active>, context: &str, events: &Events) -> Option<Active> {
    match result {
        Ok(session) => {
            let user_id = session
                .client
                .user_id()
                .map(ToString::to_string)
                .unwrap_or_default();
            emit(
                events,
                CoreEvent::Session(SessionState::LoggedIn { user_id }),
            );
            Some(session)
        }
        Err(error) => {
            report(events, context, format!("{error:#}"));
            emit(events, CoreEvent::Session(SessionState::LoggedOut));
            None
        }
    }
}

async fn build_client(config: &CoreConfig, homeserver: &str, passphrase: &str) -> Result<Client> {
    Client::builder()
        .server_name_or_homeserver_url(homeserver)
        .sqlite_store(store::sdk_store(&config.data_dir), Some(passphrase))
        .with_encryption_settings(EncryptionSettings {
            auto_enable_cross_signing: true,
            backup_download_strategy: BackupDownloadStrategy::AfterDecryptionFailure,
            auto_enable_backups: true,
        })
        .build()
        .await
        .context("Homeserver nicht erreichbar")
}

async fn login(
    config: &CoreConfig,
    homeserver: &str,
    username: &str,
    password: &str,
) -> Result<Client> {
    if store::load_account(&config.data_dir)?.is_some() {
        bail!(
            "Es liegt eine gespeicherte Sitzung vor. Bitte zuerst wiederherstellen und abmelden."
        );
    }
    // Reste eines früheren Versuchs gehören zu einem anderen Gerät.
    store::clear(&config.data_dir).await?;
    match sign_in(config, homeserver, username, password).await {
        Ok(client) => Ok(client),
        Err(error) => match store::clear(&config.data_dir).await {
            Ok(()) => Err(error),
            Err(cleanup) => Err(error.context(format!("Aufräumen scheiterte: {cleanup}"))),
        },
    }
}

async fn sign_in(
    config: &CoreConfig,
    homeserver: &str,
    username: &str,
    password: &str,
) -> Result<Client> {
    let mut account = Account {
        homeserver: homeserver.to_owned(),
        id: store::random_hex()?,
    };
    let mut secrets = Secrets {
        store_passphrase: store::random_hex()?,
        session: None,
    };
    // Vor der Anmeldung schreiben: ohne Schlüsselspeicher entsteht so kein
    // verwaistes Gerät auf dem Server.
    store::save_account(&config.data_dir, &account)?;
    store::save_secrets(&config.data_dir, &account.id, &secrets).await?;

    let client = build_client(config, homeserver, &secrets.store_passphrase).await?;
    client
        .matrix_auth()
        .login_username(username, password)
        .initial_device_display_name("Rust Matrix Client")
        .await?;
    secrets.session = client.matrix_auth().session();
    if secrets.session.is_none() {
        bail!("keine Sitzung nach der Anmeldung");
    }
    store::save_secrets(&config.data_dir, &account.id, &secrets).await?;
    account.homeserver = client.homeserver().to_string();
    store::save_account(&config.data_dir, &account)?;
    Ok(client)
}

async fn restore(config: &CoreConfig) -> Result<Option<Client>> {
    let Some(account) = store::load_account(&config.data_dir)? else {
        return Ok(None);
    };
    let secrets = store::load_secrets(&config.data_dir, &account.id).await?;
    let Some(session) = secrets.session else {
        store::clear(&config.data_dir).await?;
        return Ok(None);
    };
    let client = build_client(config, &account.homeserver, &secrets.store_passphrase).await?;
    client.restore_session(session).await?;
    Ok(Some(client))
}

async fn activate(
    client: Client,
    events: &Events,
    expired: &UnboundedSender<()>,
) -> Result<Active> {
    let mut tasks = JoinSet::new();

    let mut session_changes = client.subscribe_to_session_changes();
    let expired = expired.clone();
    tasks.spawn(async move {
        loop {
            match session_changes.recv().await {
                Ok(SessionChange::UnknownToken(_)) => {
                    let _ = expired.send(());
                }
                Ok(SessionChange::TokensRefreshed) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });

    let sync = Arc::new(
        SyncService::builder(client.clone())
            .with_offline_mode()
            .build()
            .await?,
    );
    tasks.spawn(supervise_sync(client.clone(), sync.clone(), events.clone()));
    media::limit_cache(&client, events).await;
    let notifications = room_details::notification_settings(&client).await;
    notify::register(&client, Arc::downgrade(&notifications), events.clone()).await;
    tasks.spawn(rooms::watch(sync.room_list_service(), events.clone()));
    tasks.spawn(spaces::watch(client.clone(), events.clone()));
    let verification = Flow::default();
    let (incoming_tx, mut incoming) = tokio::sync::mpsc::unbounded_channel();
    crypto::listen(&client, incoming_tx);
    let flow = verification.clone();
    let flow_events = events.clone();
    tasks.spawn(async move {
        let mut running = JoinSet::new();
        while let Some(request) = incoming.recv().await {
            // Eine neue Anfrage löst die alte ab.
            running.abort_all();
            running.spawn(crypto::drive(flow.clone(), request, flow_events.clone()));
        }
    });
    tasks.spawn(crypto::watch_status(client.clone(), events.clone()));
    tasks.spawn(own_profile(client.clone(), events.clone()));
    sync.start().await;

    Ok(Active {
        client,
        sync,
        open_rooms: HashMap::new(),
        verification,
        notifications,
        watched: None,
        stale: Arc::default(),
        user_search: None,
        widgets: widgets::Sessions::default(),
        tasks,
    })
}

/// Meldet den Sync-Zustand und startet den Sync nach Fehlern neu.
async fn supervise_sync(client: Client, sync: Arc<SyncService>, events: Events) {
    let mut states = sync.state();
    let mut state = states.get();
    loop {
        let mapped = match &state {
            State::Idle | State::Terminated => SyncState::Idle,
            State::Running => SyncState::Running,
            State::Offline => SyncState::Offline,
            State::Error(_) => SyncState::Error,
        };
        emit(&events, CoreEvent::Sync(mapped));
        match state {
            State::Running => {
                // Nach Netzfehlern hält die Sendewarteschlange an.
                client.send_queue().set_enabled(true).await;
            }
            State::Error(error) => {
                report(&events, "Sync", error);
                tokio::time::sleep(Duration::from_secs(5)).await;
                sync.start().await;
            }
            _ => {}
        }
        match states.next().await {
            Some(next) => state = next,
            None => break,
        }
    }
}

pub(crate) async fn own_profile(client: Client, events: Events) {
    // Ohne Netz bleibt es bei der Nutzer-ID aus `SessionState`.
    if let Ok(profile) = client.account().fetch_user_profile().await {
        let text = |key: &str| {
            profile
                .get(key)
                .and_then(|value| value.as_str().map(ToOwned::to_owned))
        };
        emit(
            &events,
            CoreEvent::Profile {
                display_name: text("displayname"),
                avatar_url: text("avatar_url"),
            },
        );
    }
}

async fn room_command(session: &mut Active, command: Command, events: &Events) -> Result<()> {
    match command {
        Command::OpenRoom { room_id } => {
            if !session.open_rooms.contains_key(&room_id) {
                let room = OpenRoom::open(
                    &session.client,
                    &session.sync.room_list_service(),
                    &room_id,
                    events.clone(),
                )
                .await?;
                session.open_rooms.insert(room_id, room);
            }
        }
        Command::CloseRoom { room_id } => {
            if let Some(room) = session.open_rooms.remove(&room_id) {
                session
                    .sync
                    .room_list_service()
                    .remove_room_subscriptions(&[room.room_id()]);
            }
        }
        Command::PaginateBack { room_id, count } => {
            open_room(session, &room_id)?.paginate_back(count, events.clone());
        }
        Command::SendText {
            room_id,
            body,
            reply_to,
        } => {
            open_room(session, &room_id)?
                .send_text(body, reply_to)
                .await?;
        }
        Command::SendSpecial {
            room_id,
            kind,
            body,
            reply_to,
        } => {
            open_room(session, &room_id)?
                .send_special(kind, body, reply_to)
                .await?;
        }
        Command::EditText { room_id, key, body } => {
            open_room(session, &room_id)?.edit_text(&key, body).await?;
        }
        Command::DeleteMessage {
            room_id,
            key,
            reason,
        } => {
            open_room(session, &room_id)?
                .delete_message(&key, reason.as_deref())
                .await?;
        }
        Command::ToggleReaction {
            room_id,
            key,
            reaction,
        } => {
            open_room(session, &room_id)?
                .toggle_reaction(&key, &reaction)
                .await?;
        }
        Command::AcceptInvite { room_id } => {
            let room = known_room(&session.client, &room_id)?;
            let events = events.clone();
            session.tasks.spawn(async move {
                if let Err(error) = room.join().await {
                    report(&events, "Einladung nicht angenommen", error);
                }
            });
        }
        Command::StartDirect { user_id } => {
            let client = session.client.clone();
            session
                .tasks
                .spawn(new_chat::direct(client, user_id, events.clone()));
        }
        Command::CreateRoom(request) => {
            let client = session.client.clone();
            session
                .tasks
                .spawn(new_chat::create(client, request, events.clone()));
        }
        Command::JoinRoom { target } => {
            let client = session.client.clone();
            session
                .tasks
                .spawn(new_chat::join(client, target, events.clone()));
        }
        Command::SearchUsers { query } => {
            if let Some(previous) = session.user_search.take() {
                previous.abort();
            }
            let client = session.client.clone();
            session.user_search = Some(session.tasks.spawn(new_chat::search_users(
                client,
                query,
                events.clone(),
            )));
        }
        Command::LeaveRoom { room_id } => {
            let room = known_room(&session.client, &room_id)?;
            if let Some(open) = session.open_rooms.remove(&room_id) {
                session
                    .sync
                    .room_list_service()
                    .remove_room_subscriptions(&[open.room_id()]);
            }
            let events = events.clone();
            session.tasks.spawn(async move {
                if let Err(error) = room.leave().await {
                    report(&events, "Raum nicht verlassen", error);
                }
            });
        }
        Command::FetchThumbnail { room_id, key } => {
            open_room(session, &room_id)?.fetch_thumbnail(key, events.clone());
        }
        Command::SaveAttachment { room_id, key, path } => {
            open_room(session, &room_id)?.save_attachment(key, path, events.clone());
        }
        Command::SendFile {
            room_id,
            path,
            caption,
            reply_to,
        } => {
            open_room(session, &room_id)?.send_file(path, caption, reply_to, events.clone());
        }
        Command::FetchImage { room_id, key } => {
            open_room(session, &room_id)?.fetch_image(key, events.clone());
        }
        Command::Search { query, room_id } => {
            let client = session.client.clone();
            session
                .tasks
                .spawn(search::run(client, query, room_id, events.clone()));
        }
        Command::FetchAvatar { url } => {
            let client = session.client.clone();
            session
                .tasks
                .spawn(media::avatar(client, url, events.clone()));
        }
        Command::WatchRoom { room_id } => {
            if let Some(previous) = session.watched.take() {
                previous.abort();
            }
            if let Some(room_id) = room_id {
                let room = known_room(&session.client, &room_id)?;
                session.watched = Some(session.tasks.spawn(room_details::watch(
                    room,
                    session.notifications.clone(),
                    session.stale.clone(),
                    events.clone(),
                )));
            }
        }
        Command::ChangeRoom { room_id, change } => {
            session.tasks.spawn(room_details::change(
                known_room(&session.client, &room_id)?,
                session.notifications.clone(),
                session.stale.clone(),
                change,
                events.clone(),
            ));
        }
        Command::ChangeProfile { change } => {
            session.tasks.spawn(room_details::change_profile(
                session.client.clone(),
                change,
                events.clone(),
            ));
        }
        Command::LoadWidgets { room_id } => {
            let room = known_room(&session.client, &room_id)?;
            session.tasks.spawn(widgets::load(room, events.clone()));
        }
        Command::AddWidget { room_id, name, url } => {
            let room = known_room(&session.client, &room_id)?;
            session
                .tasks
                .spawn(widgets::add(room, name, url, events.clone()));
        }
        Command::RemoveWidget { room_id, widget_id } => {
            let room = known_room(&session.client, &room_id)?;
            session
                .tasks
                .spawn(widgets::remove(room, widget_id, events.clone()));
        }
        Command::StartWidget {
            session: id,
            room_id,
            widget,
            dark,
        } => {
            let room = known_room(&session.client, &room_id)?;
            session
                .widgets
                .start(id, room, widget, dark, &mut session.tasks, events.clone())?;
        }
        Command::WidgetLoaded { session: id } => {
            session
                .widgets
                .loaded(id, &mut session.tasks, events.clone());
        }
        Command::WidgetMessage {
            session: id,
            message,
        } => session.widgets.message(id, message),
        Command::AnswerWidgetCapabilities { session: id, allow } => {
            session.widgets.answer(id, allow)?;
        }
        Command::StopWidget { session: id } => session.widgets.stop(id),
        Command::RequestVerification => {
            let request = crypto::request(&session.client).await?;
            session.tasks.spawn(crypto::drive(
                session.verification.clone(),
                request,
                events.clone(),
            ));
        }
        Command::AcceptVerification => session.verification.accept().await?,
        Command::CompareEmojis => session.verification.compare().await?,
        Command::ConfirmVerification => session.verification.confirm().await?,
        Command::CancelVerification => session.verification.cancel().await?,
        Command::Recover { secret } => {
            let client = session.client.clone();
            session
                .tasks
                .spawn(crypto::recover(client, secret, events.clone()));
        }
        Command::EnableRecovery => {
            let client = session.client.clone();
            session
                .tasks
                .spawn(crypto::enable_recovery(client, events.clone()));
        }
        Command::Login { .. }
        | Command::RestoreSession
        | Command::Logout
        | Command::Shutdown
        | Command::CheckUpdate { .. }
        | Command::DownloadUpdate(_) => {
            unreachable!("wird in `run` behandelt")
        }
    }
    Ok(())
}

fn known_room(client: &Client, room_id: &str) -> Result<Room> {
    let id = RoomId::parse(room_id)?;
    client
        .get_room(&id)
        .ok_or_else(|| anyhow!("Raum {room_id} ist unbekannt"))
}

fn open_room<'a>(session: &'a Active, room_id: &str) -> Result<&'a OpenRoom> {
    session
        .open_rooms
        .get(room_id)
        .ok_or_else(|| anyhow!("Raum {room_id} ist nicht geöffnet"))
}
