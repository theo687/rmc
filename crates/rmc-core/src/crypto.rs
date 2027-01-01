//! Geräteverifizierung (Emoji-Vergleich) und Schlüssel-Backup.
//!
//! Verifiziert werden nur eigene Geräte, nicht andere Personen.

use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Result, anyhow};
use futures_util::{Stream, StreamExt, pin_mut, stream};
use matrix_sdk::Client;
use matrix_sdk::encryption::VerificationState as SdkDeviceState;
use matrix_sdk::encryption::recovery::{RecoveryError, RecoveryState as SdkRecovery};
use matrix_sdk::encryption::verification::{
    SasState, SasVerification, Verification, VerificationRequest, VerificationRequestState,
};
use matrix_sdk::ruma::events::key::verification::request::ToDeviceKeyVerificationRequestEvent;
use tokio::sync::mpsc::UnboundedSender;

use crate::engine::{Events, emit, report};
use crate::{CoreEvent, Emoji, RecoveryState, Secret, VerificationState};

/// Der laufende Verifizierungsvorgang; es gibt höchstens einen.
#[derive(Clone, Default)]
pub(crate) struct Flow(Arc<Mutex<Current>>);

#[derive(Default)]
struct Current {
    request: Option<VerificationRequest>,
    sas: Option<SasVerification>,
}

impl Flow {
    fn lock(&self) -> std::sync::MutexGuard<'_, Current> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn request(&self) -> Result<VerificationRequest> {
        self.lock()
            .request
            .clone()
            .ok_or_else(|| anyhow!("es läuft keine Verifizierung"))
    }

    pub(crate) async fn accept(&self) -> Result<()> {
        self.request()?.accept().await?;
        Ok(())
    }

    pub(crate) async fn compare(&self) -> Result<()> {
        self.request()?.start_sas().await?;
        Ok(())
    }

    pub(crate) async fn confirm(&self) -> Result<()> {
        let sas = self.lock().sas.clone();
        sas.ok_or_else(|| anyhow!("noch keine Emojis zum Bestätigen"))?
            .confirm()
            .await?;
        Ok(())
    }

    pub(crate) async fn cancel(&self) -> Result<()> {
        let sas = self.lock().sas.clone();
        match sas {
            Some(sas) => sas.cancel().await?,
            None => self.request()?.cancel().await?,
        }
        Ok(())
    }
}

/// Eingehende Anfragen eigener Geräte an [`drive`] weiterreichen.
pub(crate) fn listen(client: &Client, incoming: UnboundedSender<VerificationRequest>) {
    client.add_event_handler(
        move |event: ToDeviceKeyVerificationRequestEvent, client: Client| {
            let incoming = incoming.clone();
            async move {
                if let Some(request) = client
                    .encryption()
                    .get_verification_request(&event.sender, &event.content.transaction_id)
                    .await
                {
                    let _ = incoming.send(request);
                }
            }
        },
    );
}

/// Bittet die anderen eigenen Geräte um Verifizierung.
pub(crate) async fn request(client: &Client) -> Result<VerificationRequest> {
    let user_id = client
        .user_id()
        .ok_or_else(|| anyhow!("nicht angemeldet"))?;
    let identity = client
        .encryption()
        .request_user_identity(user_id)
        .await?
        .ok_or_else(|| {
            anyhow!(
                "dieses Konto hat noch keine Cross-Signing-Identität; zuerst Recovery einrichten"
            )
        })?;
    Ok(identity.request_verification().await?)
}

/// Verfolgt einen Vorgang bis zum Ende und meldet jeden Schritt.
pub(crate) async fn drive(flow: Flow, request: VerificationRequest, events: Events) {
    if !request.is_self_verification() {
        return;
    }
    *flow.lock() = Current {
        request: Some(request.clone()),
        sas: None,
    };
    let send = |state| emit(&events, CoreEvent::Verification(state));
    let requested = |device_id: String| VerificationState::Requested {
        user_id: request.other_user_id().to_string(),
        device_id,
        incoming: !request.we_started(),
    };

    let states = stream::once(std::future::ready(request.state())).chain(request.changes());
    pin_mut!(states);
    while let Some(state) = states.next().await {
        match state {
            VerificationRequestState::Created { .. } => send(requested(String::new())),
            VerificationRequestState::Requested {
                other_device_data, ..
            } => send(requested(other_device_data.device_id().to_string())),
            // Wer angefragt hat, startet den Emoji-Vergleich.
            VerificationRequestState::Ready { .. } if request.we_started() => {
                if let Err(error) = request.start_sas().await {
                    report(&events, "Verifizierung", error);
                }
            }
            // Manche Clients warten hier auf einen weiteren Klick. Ohne
            // Rückmeldung sähe „Annehmen“ wirkungslos aus.
            VerificationRequestState::Ready { .. } => send(VerificationState::Accepted),
            VerificationRequestState::Transitioned {
                verification: Verification::SasV1(sas),
            } => {
                flow.lock().sas = Some(sas.clone());
                compare(sas, &events).await;
                break;
            }
            VerificationRequestState::Transitioned { .. } => {
                report(&events, "Verifizierung", "Methode wird nicht unterstützt");
                break;
            }
            VerificationRequestState::Done => {
                send(VerificationState::Done);
                break;
            }
            VerificationRequestState::Cancelled(info) => {
                send(VerificationState::Cancelled {
                    reason: info.reason().to_owned(),
                });
                break;
            }
        }
    }
}

async fn compare(sas: SasVerification, events: &Events) {
    let states: std::pin::Pin<Box<dyn Stream<Item = SasState> + Send>> =
        Box::pin(stream::once(std::future::ready(sas.state())).chain(sas.changes()));
    pin_mut!(states);
    while let Some(state) = states.next().await {
        let send = |state| emit(events, CoreEvent::Verification(state));
        match state {
            // Nur der Empfänger von `m.key.verification.start` sieht `Started`.
            // `we_started` taugt dafür nicht: es meint die Anfrage, und den
            // Vergleich kann auch die angefragte Seite starten.
            SasState::Started { .. } => {
                if let Err(error) = sas.accept().await {
                    report(events, "Verifizierung", error);
                }
            }
            SasState::KeysExchanged { emojis, .. } => match emojis {
                Some(emojis) => send(VerificationState::Emojis(
                    emojis
                        .emojis
                        .iter()
                        .map(|emoji| Emoji {
                            symbol: emoji.symbol.to_owned(),
                            description: emoji.description.to_owned(),
                        })
                        .collect(),
                )),
                None => {
                    report(events, "Verifizierung", "Gegenstelle kann keine Emojis");
                    let _ = sas.cancel().await;
                }
            },
            SasState::Done { .. } => {
                send(VerificationState::Done);
                break;
            }
            SasState::Cancelled(info) => {
                send(VerificationState::Cancelled {
                    reason: info.reason().to_owned(),
                });
                break;
            }
            _ => {}
        }
    }
}

/// Meldet Verifizierungs- und Backup-Status bei jeder Änderung.
pub(crate) async fn watch_status(client: Client, events: Events) {
    let encryption = client.encryption();
    let mut device = encryption.verification_state();
    let recovery = encryption.recovery();
    let mut recovery_states = Box::pin(recovery.state_stream());
    let mut device_state = device.get();
    let mut recovery_state = recovery.state();
    let mut reported = None;
    loop {
        let status = (
            device_state == SdkDeviceState::Verified,
            match recovery_state {
                SdkRecovery::Unknown => RecoveryState::Unknown,
                SdkRecovery::Enabled => RecoveryState::Enabled,
                SdkRecovery::Disabled => RecoveryState::Disabled,
                SdkRecovery::Incomplete => RecoveryState::Incomplete,
            },
        );
        // Das SDK meldet auch unveränderte Werte.
        if reported.replace(status) != Some(status) {
            emit(
                &events,
                CoreEvent::Encryption {
                    device_verified: status.0,
                    recovery: status.1,
                },
            );
        }
        tokio::select! {
            Some(next) = device.next() => device_state = next,
            Some(next) = recovery_states.next() => recovery_state = next,
            else => break,
        }
    }
}

pub(crate) async fn recover(client: Client, secret: String, events: Events) {
    if let Err(error) = client.encryption().recovery().recover(secret.trim()).await {
        report(&events, "Wiederherstellung fehlgeschlagen", error);
    }
}

pub(crate) async fn enable_recovery(client: Client, events: Events) {
    let recovery = client.encryption().recovery();
    match recovery.enable().wait_for_backups_to_upload().await {
        Ok(key) => emit(&events, CoreEvent::RecoveryKey { key: Secret(key) }),
        Err(RecoveryError::BackupExistsOnServer) => report(
            &events,
            "Schlüssel-Backup",
            "auf dem Server liegt bereits ein Backup; bitte mit dem Wiederherstellungsschlüssel laden",
        ),
        Err(error) => report(&events, "Schlüssel-Backup", error),
    }
}
