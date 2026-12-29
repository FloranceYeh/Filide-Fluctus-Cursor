//! Wire protocol shared between the KWin effect (display layer) and this engine.
//! Keep in sync with `poc/kwin-effect/fluctus_cursor_effect.cpp`.

/// Shared-memory frame area layout. Header fields are little-endian `u32`/`u64`.
pub const SHM_MAGIC: u32 = 0x464C_4355; // "FLCU"
pub const SHM_VERSION: u32 = 1;
pub const SHM_HEADER_SIZE: usize = 64;
pub const MAX_EDGE: u32 = 256;
pub const SHM_SLOT_SIZE: usize = (MAX_EDGE as usize) * (MAX_EDGE as usize) * 4;
pub const SHM_SLOT_COUNT: usize = 3;
pub const SHM_TOTAL_SIZE: usize = SHM_HEADER_SIZE + SHM_SLOT_SIZE * SHM_SLOT_COUNT;

/// Offset of the release-published frame sequence number inside the header.
pub const SHM_SEQ_OFFSET: usize = 32;
/// Frame area state values.
pub const SHM_STATE_BLANK: u32 = 0;
pub const SHM_STATE_FRAME: u32 = 1;

// Effect -> engine messages.
pub const MSG_MOTION: u32 = 1;
pub const MSG_BUTTON: u32 = 2;
pub const MSG_AXIS: u32 = 3;
pub const MSG_KIND: u32 = 4;
pub const MSG_SUSPEND: u32 = 5;
pub const MSG_RESUME: u32 = 6;
pub const MSG_SCALE: u32 = 7;

// Engine -> effect messages.
pub const MSG_FRAME_READY: u32 = 100;
pub const MSG_YIELD: u32 = 101;

/// Input events delivered by the KWin effect.
#[derive(Debug, Clone, PartialEq)]
pub enum InputMessage {
    Motion {
        buttons: u32,
        x: f32,
        y: f32,
    },
    Button {
        button: u32,
        pressed: bool,
        x: f32,
        y: f32,
    },
    Axis {
        v120: i32,
        x: f32,
        y: f32,
    },
    Kind(String),
    Suspend,
    Resume,
    Scale(f32),
}

/// Encodes one framed message: `[u32 type][u32 len][payload]` little-endian.
pub fn encode_message(kind: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn encode_motion(buttons: u32, x: f32, y: f32) -> Vec<u8> {
    let mut payload = Vec::with_capacity(12);
    payload.extend_from_slice(&buttons.to_le_bytes());
    payload.extend_from_slice(&x.to_le_bytes());
    payload.extend_from_slice(&y.to_le_bytes());
    encode_message(MSG_MOTION, &payload)
}

pub fn encode_button(button: u32, pressed: bool, x: f32, y: f32) -> Vec<u8> {
    let mut payload = Vec::with_capacity(16);
    payload.extend_from_slice(&button.to_le_bytes());
    payload.extend_from_slice(&u32::from(pressed).to_le_bytes());
    payload.extend_from_slice(&x.to_le_bytes());
    payload.extend_from_slice(&y.to_le_bytes());
    encode_message(MSG_BUTTON, &payload)
}

pub fn encode_axis(v120: i32, x: f32, y: f32) -> Vec<u8> {
    let mut payload = Vec::with_capacity(12);
    payload.extend_from_slice(&v120.to_le_bytes());
    payload.extend_from_slice(&x.to_le_bytes());
    payload.extend_from_slice(&y.to_le_bytes());
    encode_message(MSG_AXIS, &payload)
}

pub fn encode_kind(name: &str) -> Vec<u8> {
    encode_message(MSG_KIND, name.as_bytes())
}

pub fn encode_suspend() -> Vec<u8> {
    encode_message(MSG_SUSPEND, &[])
}

pub fn encode_resume() -> Vec<u8> {
    encode_message(MSG_RESUME, &[])
}

pub fn encode_scale(scale: f32) -> Vec<u8> {
    encode_message(MSG_SCALE, &scale.to_le_bytes())
}

/// Encodes an engine -> effect notification.
pub fn encode_notification(kind: u32) -> Vec<u8> {
    encode_message(kind, &[])
}

fn le_u32(bytes: &[u8]) -> Option<u32> {
    let chunk: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    Some(u32::from_le_bytes(chunk))
}

fn le_i32(bytes: &[u8]) -> Option<i32> {
    let chunk: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    Some(i32::from_le_bytes(chunk))
}

fn le_f32(bytes: &[u8]) -> Option<f32> {
    let chunk: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    Some(f32::from_le_bytes(chunk))
}

const MAX_MESSAGE_LEN: usize = 4096;

/// Decodes all complete messages from `buffer`, removing consumed bytes.
/// Unknown or malformed messages are skipped; oversized frames drop the buffer.
pub fn decode_messages(buffer: &mut Vec<u8>) -> Vec<InputMessage> {
    let mut messages = Vec::new();
    let mut offset = 0usize;
    while buffer.len() - offset >= 8 {
        let Some(kind) = le_u32(&buffer[offset..]) else {
            break;
        };
        let Some(len) = le_u32(&buffer[offset + 4..]) else {
            break;
        };
        let len = len as usize;
        if len > MAX_MESSAGE_LEN {
            buffer.clear();
            return messages;
        }
        if buffer.len() - offset < 8 + len {
            break;
        }
        let payload = &buffer[offset + 8..offset + 8 + len];
        let message = match kind {
            MSG_MOTION if payload.len() == 12 => {
                match (
                    le_u32(&payload[0..]),
                    le_f32(&payload[4..]),
                    le_f32(&payload[8..]),
                ) {
                    (Some(buttons), Some(x), Some(y)) => {
                        Some(InputMessage::Motion { buttons, x, y })
                    }
                    _ => None,
                }
            }
            MSG_BUTTON if payload.len() == 16 => match (
                le_u32(&payload[0..]),
                le_u32(&payload[4..]),
                le_f32(&payload[8..]),
                le_f32(&payload[12..]),
            ) {
                (Some(button), Some(pressed), Some(x), Some(y)) => Some(InputMessage::Button {
                    button,
                    pressed: pressed != 0,
                    x,
                    y,
                }),
                _ => None,
            },
            MSG_AXIS if payload.len() == 12 => match (
                le_i32(&payload[0..]),
                le_f32(&payload[4..]),
                le_f32(&payload[8..]),
            ) {
                (Some(v120), Some(x), Some(y)) => Some(InputMessage::Axis { v120, x, y }),
                _ => None,
            },
            MSG_KIND => Some(InputMessage::Kind(
                String::from_utf8_lossy(payload).into_owned(),
            )),
            MSG_SUSPEND => Some(InputMessage::Suspend),
            MSG_RESUME => Some(InputMessage::Resume),
            MSG_SCALE if payload.len() == 4 => le_f32(payload).map(InputMessage::Scale),
            _ => None,
        };
        if let Some(message) = message {
            messages.push(message);
        }
        offset += 8 + len;
    }
    if offset > 0 {
        buffer.drain(..offset);
    }
    messages
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_messages_and_keeps_partial_frame() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&encode_motion(5, 12.5, -3.25));
        buffer.extend_from_slice(&encode_button(0, true, 1.0, 2.0));
        buffer.extend_from_slice(&encode_axis(-240, 3.0, 4.0));
        buffer.extend_from_slice(&encode_kind("left_ptr"));
        buffer.extend_from_slice(&encode_scale(1.25));
        let partial = encode_suspend();
        buffer.extend_from_slice(&partial[..5]);

        let messages = decode_messages(&mut buffer);
        assert_eq!(messages.len(), 5);
        assert_eq!(
            messages[0],
            InputMessage::Motion {
                buttons: 5,
                x: 12.5,
                y: -3.25
            }
        );
        assert_eq!(
            messages[1],
            InputMessage::Button {
                button: 0,
                pressed: true,
                x: 1.0,
                y: 2.0
            }
        );
        assert_eq!(
            messages[2],
            InputMessage::Axis {
                v120: -240,
                x: 3.0,
                y: 4.0
            }
        );
        assert_eq!(messages[3], InputMessage::Kind("left_ptr".to_owned()));
        assert_eq!(messages[4], InputMessage::Scale(1.25));
        assert_eq!(buffer.len(), 5);

        buffer.extend_from_slice(&partial[5..]);
        let messages = decode_messages(&mut buffer);
        assert_eq!(messages, vec![InputMessage::Suspend]);
        assert!(buffer.is_empty());
    }

    #[test]
    fn skips_unknown_types_and_rejects_oversized_frames() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&encode_message(999, b"ignored"));
        buffer.extend_from_slice(&encode_resume());
        let messages = decode_messages(&mut buffer);
        assert_eq!(messages, vec![InputMessage::Resume]);

        let mut buffer = Vec::new();
        buffer.extend_from_slice(&MSG_KIND.to_le_bytes());
        buffer.extend_from_slice(&(MAX_MESSAGE_LEN as u32 + 1).to_le_bytes());
        let messages = decode_messages(&mut buffer);
        assert!(messages.is_empty());
        assert!(buffer.is_empty());
    }
}
