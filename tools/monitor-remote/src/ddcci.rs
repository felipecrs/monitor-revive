//! The DDC/CI messages and the EDID ID, for Linux, where the program speaks I2C itself.

fn checksum(start: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(start, |sum, b| sum ^ b)
}

/// Source address, length, body and checksum, as written to the display.
fn message(body: &[u8]) -> Vec<u8> {
    let mut out = vec![0x51, 0x80 | body.len() as u8];
    out.extend_from_slice(body);
    out.push(checksum(0x6E, &out));
    out
}

pub fn get(code: u8) -> Vec<u8> {
    message(&[0x01, code])
}

pub fn set(code: u8, value: u16) -> Vec<u8> {
    let [high, low] = value.to_be_bytes();
    message(&[0x03, code, high, low])
}

/// The 11-byte answer to `get`: (current, maximum).
pub fn reply(code: u8, data: &[u8; 11]) -> Result<(u32, u32), &'static str> {
    let [
        from,
        length,
        op,
        result,
        echoed,
        _,
        max_high,
        max_low,
        high,
        low,
        sum,
    ] = *data;
    if checksum(0x50, &data[..10]) != sum {
        return Err("bad reply checksum");
    }
    if (from, length, op, echoed) != (0x6E, 0x88, 0x02, code) {
        return Err("not the reply to this request");
    }
    if result != 0 {
        return Err("the monitor does not support the code");
    }
    Ok((
        u32::from(u16::from_be_bytes([high, low])),
        u32::from(u16::from_be_bytes([max_high, max_low])),
    ))
}

/// Maker and product from an EDID, e.g. `SAM1016`, as Windows names it.
pub fn edid_id(edid: &[u8]) -> Option<String> {
    let header = edid.get(8..12)?;
    let maker = u16::from_be_bytes([header[0], header[1]]);
    let letter = |shift: u16| char::from(b'@' + ((maker >> shift) & 0x1F) as u8);
    let product = u16::from_le_bytes([header[2], header[3]]);
    Some(format!(
        "{}{}{}{product:04X}",
        letter(10),
        letter(5),
        letter(0)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_and_replies() {
        // brightness, as in the DDC/CI standard's get and set requests
        assert_eq!(get(0x10), [0x51, 0x82, 0x01, 0x10, 0xAC]);
        assert_eq!(set(0x10, 50), [0x51, 0x84, 0x03, 0x10, 0x00, 0x32, 0x9A]);
        let mut data = [0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 100, 0x00, 50, 0];
        data[10] = checksum(0x50, &data[..10]);
        assert_eq!(reply(0x10, &data), Ok((50, 100)));
        assert!(reply(0x12, &data).is_err());
        data[9] ^= 1;
        assert_eq!(reply(0x10, &data), Err("bad reply checksum"));

        let mut edid = [0; 128];
        edid[8..12].copy_from_slice(&[0x4C, 0x2D, 0x16, 0x10]);
        assert_eq!(edid_id(&edid).as_deref(), Some("SAM1016"));
        assert_eq!(edid_id(&[]), None);
    }
}
