//! Bilder und Dateien. Heruntergeladenes liegt nur im Medienspeicher des SDK,
//! also verschlüsselt und mit festem Höchstmaß.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use matrix_sdk::Client;
use matrix_sdk::attachment::{AttachmentInfo, BaseFileInfo, BaseImageInfo};
use matrix_sdk::media::{
    MediaFormat, MediaRequestParameters, MediaRetentionPolicy, MediaThumbnailSettings,
};
use matrix_sdk::ruma::UInt;
use matrix_sdk::ruma::api::client::media::get_content_thumbnail::v3::Method;
use matrix_sdk::ruma::events::Mentions;
use matrix_sdk::ruma::events::room::MediaSource;
use matrix_sdk::ruma::events::room::message::{MessageType, TextMessageEventContent};
use matrix_sdk_ui::timeline::{
    AttachmentConfig, AttachmentSource, MsgLikeKind, Timeline, TimelineItemContent,
};

use crate::engine::{Events, emit, report};
use crate::mentions::Directory;
use crate::svg;
use crate::timeline::find_event;
use crate::{Attachment, AttachmentKind, CoreEvent, markdown};

const MAX_CACHE: u64 = 200 * 1024 * 1024;
const MAX_CACHED_FILE: u64 = 20 * 1024 * 1024;
/// Größere Originale werden nicht als Vorschau geladen.
const MAX_PREVIEW: u64 = 10 * 1024 * 1024;
const MAX_UPLOAD: u64 = 100 * 1024 * 1024;

pub(crate) async fn limit_cache(client: &Client, events: &Events) {
    let policy = MediaRetentionPolicy::new()
        .with_max_cache_size(Some(MAX_CACHE))
        .with_max_file_size(Some(MAX_CACHED_FILE));
    if let Err(error) = client.media().set_media_retention_policy(policy).await {
        report(events, "Medien-Cache nicht begrenzt", error);
    }
}

/// Kantenlänge der Avatarbilder in Pixeln.
const AVATAR_SIZE: u32 = 96;
/// SVG lässt sich beliebig scharf rastern, also auch für skalierte Bildschirme.
const SVG_SIZE: u32 = 192;
/// Längere Seite einer SVG-Vorschau im Chat.
const SVG_PREVIEW_SIZE: u32 = 800;
/// Kantenlänge eines SVG in der Großansicht.
const SVG_VIEW_SIZE: u32 = 2048;

/// Wartezeiten vor weiteren Versuchen, etwa direkt nach dem Start oder wenn ein
/// fremder Server noch nicht geantwortet hat.
const AVATAR_RETRIES: [u64; 2] = [2, 10];

pub(crate) async fn avatar(client: Client, url: String, events: Events) {
    let mut data = load_avatar(&client, &url).await;
    for seconds in AVATAR_RETRIES {
        if data.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        data = load_avatar(&client, &url).await;
    }
    // Fehlende Bilder sind alltäglich; die Oberfläche zeigt dann Buchstaben.
    let data = match data.ok().filter(|data| data.len() as u64 <= MAX_PREVIEW) {
        // Server verkleinern SVG nicht, und die Oberfläche zeigt nur Pixelbilder.
        Some(data) if svg::is_svg(&data) => {
            tokio::task::spawn_blocking(move || svg::to_square_png(&data, SVG_SIZE))
                .await
                .ok()
                .flatten()
        }
        data => data,
    }
    .map(Arc::new);
    emit(&events, CoreEvent::Avatar { url, data });
}

/// Die Verkleinerung des Servers, sonst das Original: nicht jedes Bild kann ein
/// Server verkleinern.
async fn load_avatar(client: &Client, url: &str) -> matrix_sdk::Result<Vec<u8>> {
    let request = |format| MediaRequestParameters {
        source: MediaSource::Plain(url.into()),
        format,
    };
    let thumbnail = MediaFormat::Thumbnail(MediaThumbnailSettings::with_method(
        Method::Crop,
        AVATAR_SIZE.into(),
        AVATAR_SIZE.into(),
    ));
    let media = client.media();
    match media.get_media_content(&request(thumbnail), true).await {
        Ok(data) => Ok(data),
        Err(_) => {
            media
                .get_media_content(&request(MediaFormat::File), true)
                .await
        }
    }
}

/// Bildformat am Inhalt; nur was die Oberfläche auch zeigen kann.
pub(crate) fn image_mime(data: &[u8]) -> Option<mime_guess::Mime> {
    use imagesize::ImageType;
    use mime_guess::mime;
    match imagesize::image_type(data).ok()? {
        ImageType::Png => Some(mime::IMAGE_PNG),
        ImageType::Jpeg => Some(mime::IMAGE_JPEG),
        ImageType::Gif => Some(mime::IMAGE_GIF),
        ImageType::Webp => "image/webp".parse().ok(),
        _ => None,
    }
}

pub(crate) fn describe(msgtype: &MessageType) -> Option<Attachment> {
    let number = |value: Option<UInt>| value.map(u64::from);
    let pixels = |value: Option<UInt>| value.and_then(|v| u32::try_from(u64::from(v)).ok());
    let attachment = |kind, filename: &str, mime: Option<&String>, size| Attachment {
        kind,
        filename: filename.to_owned(),
        mime: mime.cloned(),
        size,
        width: None,
        height: None,
    };
    Some(match msgtype {
        MessageType::Image(content) => {
            let info = content.info.as_deref();
            Attachment {
                width: pixels(info.and_then(|i| i.width)),
                height: pixels(info.and_then(|i| i.height)),
                ..attachment(
                    AttachmentKind::Image,
                    content.filename(),
                    info.and_then(|i| i.mimetype.as_ref()),
                    number(info.and_then(|i| i.size)),
                )
            }
        }
        MessageType::Video(content) => {
            let info = content.info.as_deref();
            Attachment {
                width: pixels(info.and_then(|i| i.width)),
                height: pixels(info.and_then(|i| i.height)),
                ..attachment(
                    AttachmentKind::Video,
                    content.filename(),
                    info.and_then(|i| i.mimetype.as_ref()),
                    number(info.and_then(|i| i.size)),
                )
            }
        }
        MessageType::Audio(content) => {
            let info = content.info.as_deref();
            attachment(
                AttachmentKind::Audio,
                content.filename(),
                info.and_then(|i| i.mimetype.as_ref()),
                number(info.and_then(|i| i.size)),
            )
        }
        MessageType::File(content) => {
            let info = content.info.as_deref();
            attachment(
                AttachmentKind::File,
                content.filename(),
                info.and_then(|i| i.mimetype.as_ref()),
                number(info.and_then(|i| i.size)),
            )
        }
        _ => return None,
    })
}

async fn message_type(timeline: &Timeline, key: &str) -> Result<MessageType> {
    let event = find_event(timeline, key).await?;
    match event.content() {
        TimelineItemContent::MsgLike(content) => match &content.kind {
            MsgLikeKind::Message(message) => Ok(message.msgtype().clone()),
            _ => bail!("Die Nachricht hat keinen Anhang"),
        },
        _ => bail!("Die Nachricht hat keinen Anhang"),
    }
}

async fn fetch(timeline: &Timeline, source: MediaSource, format: MediaFormat) -> Result<Vec<u8>> {
    let request = MediaRequestParameters { source, format };
    Ok(timeline
        .room()
        .client()
        .media()
        .get_media_content(&request, true)
        .await?)
}

/// Vorschaubild: das mitgeschickte, sonst eines vom Server, sonst das Original.
pub(crate) async fn thumbnail(timeline: &Timeline, key: &str) -> Result<Option<Vec<u8>>> {
    let (source, thumbnail, size) = match message_type(timeline, key).await? {
        MessageType::Image(content) => {
            let info = content.info.as_deref();
            (
                Some(content.source.clone()),
                info.and_then(|i| i.thumbnail_source.clone()),
                info.and_then(|i| i.size),
            )
        }
        MessageType::Video(content) => (
            None,
            content
                .info
                .as_deref()
                .and_then(|i| i.thumbnail_source.clone()),
            None,
        ),
        _ => return Ok(None),
    };
    let data = match (thumbnail, source) {
        (Some(thumbnail), _) => fetch(timeline, thumbnail, MediaFormat::File).await?,
        // Verschlüsselte Dateien kann der Server nicht verkleinern.
        (None, Some(source @ MediaSource::Plain(_))) => {
            let settings = MediaThumbnailSettings::new(800u32.into(), 600u32.into());
            fetch(timeline, source, MediaFormat::Thumbnail(settings)).await?
        }
        (None, Some(source)) if size.is_some_and(|size| u64::from(size) <= MAX_PREVIEW) => {
            fetch(timeline, source, MediaFormat::File).await?
        }
        _ => return Ok(None),
    };
    // Die Größenangabe stammt vom Absender.
    if data.len() as u64 > MAX_PREVIEW {
        return Ok(None);
    }
    if svg::is_svg(&data) {
        let png = tokio::task::spawn_blocking(move || svg::to_png(&data, SVG_PREVIEW_SIZE));
        return Ok(png.await?);
    }
    Ok(Some(data))
}

/// Der Anhang in Originalgröße.
pub(crate) async fn original(timeline: &Timeline, key: &str) -> Result<Vec<u8>> {
    let source = match message_type(timeline, key).await? {
        MessageType::Image(content) => content.source,
        MessageType::File(content) => content.source,
        MessageType::Audio(content) => content.source,
        MessageType::Video(content) => content.source,
        _ => bail!("Die Nachricht hat keinen Anhang"),
    };
    fetch(timeline, source, MediaFormat::File).await
}

/// Das Bild für die Großansicht; SVG wird dafür in PNG umgewandelt.
pub(crate) async fn view(timeline: &Timeline, key: &str) -> Result<Vec<u8>> {
    let data = original(timeline, key).await?;
    if !svg::is_svg(&data) {
        return Ok(data);
    }
    let png = tokio::task::spawn_blocking(move || svg::to_png(&data, SVG_VIEW_SIZE));
    png.await?.context("Das SVG lässt sich nicht darstellen")
}

pub(crate) async fn save(timeline: &Timeline, key: &str, path: &Path) -> Result<()> {
    let data = original(timeline, key).await?;
    tokio::fs::write(path, data)
        .await
        .with_context(|| format!("{} nicht beschreibbar", path.display()))
}

/// Untertext samt Markdown und Erwähnungen, wie bei Textnachrichten.
async fn caption_content(
    timeline: &Timeline,
    caption: String,
) -> (Option<TextMessageEventContent>, Option<Mentions>) {
    let members = Directory::load(timeline.room(), &caption).await;
    let content = markdown::message_content(caption, &members);
    match content.msgtype {
        MessageType::Text(text) => (Some(text), content.mentions),
        _ => (None, None),
    }
}

pub(crate) async fn send_file(
    timeline: &Timeline,
    path: PathBuf,
    caption: Option<String>,
    reply_to: Option<String>,
) -> Result<()> {
    let filename = path
        .file_name()
        .ok_or_else(|| anyhow!("kein Dateiname"))?
        .to_string_lossy()
        .into_owned();
    let metadata = tokio::fs::metadata(&path)
        .await
        .with_context(|| format!("{} nicht lesbar", path.display()))?;
    if metadata.len() > MAX_UPLOAD {
        bail!("Die Datei ist größer als {} MB", MAX_UPLOAD / 1024 / 1024);
    }
    let bytes = tokio::fs::read(&path).await?;
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let size = UInt::try_from(bytes.len() as u64).ok();
    let info = if mime.type_() == mime_guess::mime::IMAGE {
        let dimensions = imagesize::blob_size(&bytes).ok();
        AttachmentInfo::Image(BaseImageInfo {
            width: dimensions.and_then(|d| UInt::try_from(d.width as u64).ok()),
            height: dimensions.and_then(|d| UInt::try_from(d.height as u64).ok()),
            size,
            ..Default::default()
        })
    } else {
        AttachmentInfo::File(BaseFileInfo { size })
    };
    let (caption, mentions) = match caption {
        Some(caption) => caption_content(timeline, caption).await,
        None => (None, None),
    };
    let in_reply_to = match reply_to {
        Some(key) => Some(
            find_event(timeline, &key)
                .await?
                .event_id()
                .map(ToOwned::to_owned)
                .ok_or_else(|| anyhow!("Die Nachricht ist noch nicht gesendet"))?,
        ),
        None => None,
    };
    let config = AttachmentConfig {
        info: Some(info),
        caption,
        mentions,
        in_reply_to,
        ..Default::default()
    };
    timeline
        .send_attachment(AttachmentSource::Data { bytes, filename }, mime, config)
        .await?;
    Ok(())
}
