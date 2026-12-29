//! Shared node-nim messageConverter representation for favorites and transcripts.
use crate::model::ChatMessage;
use nim::{ConversationType, Message, MessageAttachment, MessageType};
use serde_json::{Value, json};

fn media_fields(raw: &str) -> serde_json::Map<String, Value> {
    let mut fields: serde_json::Map<String, Value> = serde_json::from_str(raw).unwrap_or_default();
    // Received messages can come from another device. Never resolve a path supplied
    // by a collection or merged record, even if it happens to exist locally.
    fields.retain(|key, _| {
        matches!(
            key.as_str(),
            "name"
                | "url"
                | "size"
                | "w"
                | "h"
                | "dur"
                | "ext"
                | "md5"
                | "sceneName"
                | "sen"
                | "format"
                | "type"
        )
    });
    fields
}

pub(super) fn decode(line: &str) -> Option<Message> {
    let o: Value = serde_json::from_str(line).ok()?;
    let field = |key: &str| o[key].as_str().unwrap_or_default();
    let number = |key: &str| o[key].as_u64().or_else(|| field(key).parse().ok());
    let id = |key: &str| {
        number(key)
            .map(|n| n.to_string())
            .unwrap_or_else(|| field(key).into())
    };
    let message_type = MessageType::from(i32::try_from(number("8")?).ok()?);
    let raw = field("10");
    let attachment = match message_type {
        MessageType::File | MessageType::Image | MessageType::Audio | MessageType::Video => {
            let data = Value::Object(media_fields(raw));
            let str_field = |key: &str| data[key].as_str().unwrap_or_default().to_owned();
            let num_field = |key: &str| {
                data[key]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or_default()
            };
            macro_rules! media {
                ($variant:ident,$name:ident, $($field:ident:$key:literal),*)=> {
                    MessageAttachment::$variant(Box::new(nim::$name {
                        raw:data.to_string(), name:str_field("name"),url:str_field("url"),
                        md5:str_field("md5"),ext:str_field("ext"),size:data["size"].as_u64().unwrap_or_default(),
                        upload_state:nim::MessageAttachmentUploadState::Succeeded,
                        $($field:num_field($key),)*
                        ..Default::default()
                    }))
                }
            }
            Some(match message_type {
                MessageType::Image => media!(Image,MessageImageAttachment,width:"w",height:"h"),
                MessageType::Audio => media!(Audio,MessageAudioAttachment,duration:"dur"),
                MessageType::Video => {
                    media!(Video,MessageVideoAttachment,width:"w",height:"h",duration:"dur")
                }
                _ => media!(File, MessageFileAttachment,),
            })
        }
        MessageType::Custom if !raw.is_empty() => Some(MessageAttachment::Custom(raw.into())),
        MessageType::Location if !raw.is_empty() => Some(MessageAttachment::Location(Box::new(
            nim::MessageLocationAttachment {
                raw: raw.into(),
                ..Default::default()
            },
        ))),
        _ => None,
    };
    Some(Message {
        message_type,
        attachment,
        conversation_type: match number("0") {
            Some(1) => ConversationType::Team,
            Some(5) => ConversationType::SuperTeam,
            _ => ConversationType::P2P,
        },
        receiver_id: field("1").into(),
        sender_id: field("2").into(),
        create_time: number("7").unwrap_or_default(),
        message_client_id: field("11").into(),
        message_server_id: id("12"),
        text: field("9").into(),
        server_extension: (!field("15").is_empty()).then(|| field("15").to_owned()),
        sub_type: number("41")
            .and_then(|n| n.try_into().ok())
            .unwrap_or_default(),
        ..Default::default()
    })
}

// Numeric keys mirror the public node-nim V2NIMMessageConverter wire format.
pub(super) fn encode(
    row: &ChatMessage,
    kind: ConversationType,
    merged: Option<(&str, &str)>,
) -> String {
    let m = &row.source;
    let mut ext: serde_json::Map<String, Value> = m
        .server_extension
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    if let Some((name, avatar)) = merged {
        ext.remove("yxReplyMsg");
        ext.remove("yxAitMsg");
        ext.insert("mergedMessageNickKey".into(), name.into());
        ext.insert("mergedMessageAvatarKey".into(), avatar.into());
    }
    let ext = Value::Object(ext);
    let mut attachment = m
        .attachment
        .as_ref()
        .map(|a| a.raw().to_owned())
        .unwrap_or_default();
    if let Some(file) = &row.attachment {
        let mut fields = media_fields(&attachment);
        for (key, value) in [("name", &file.name), ("url", &file.url)] {
            if !value.is_empty() {
                fields.insert(key.into(), value.as_str().into());
            }
        }
        for (key, value) in [
            ("size", file.size),
            ("w", file.width.into()),
            ("h", file.height.into()),
            ("dur", file.duration_ms.into()),
        ] {
            if value != 0 {
                fields.insert(key.into(), value.into());
            }
        }
        attachment = Value::Object(fields).to_string();
    }
    let session = match kind {
        ConversationType::Team => 1,
        ConversationType::SuperTeam => 5,
        _ => 0,
    };
    json!({"0":session,"1":m.receiver_id,"2":m.sender_id,"7":m.create_time,"8":i32::from(m.message_type),
        "9":m.text,"10":attachment,"11":m.message_client_id,"12":m.message_server_id,
        "15":ext.to_string(),"41":m.sub_type,"61":200}).to_string()
}
