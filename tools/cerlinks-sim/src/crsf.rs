//! The bits of CRSF this app needs: RC channel frames, device ping/info,
//! parameter read/write and link statistics.

pub const ADDR_BROADCAST: u8 = 0x00;
pub const SYNC: u8 = 0xC8; // also the flight controller address
pub const ADDR_RADIO: u8 = 0xEA; // the handset; we pretend to be one
pub const ADDR_RX: u8 = 0xEC;
pub const ADDR_TX: u8 = 0xEE;

pub const T_LINK_STATS: u8 = 0x14;
pub const T_RC_CHANNELS: u8 = 0x16;
pub const T_PING: u8 = 0x28;
pub const T_DEVICE_INFO: u8 = 0x29;
pub const T_PARAM_ENTRY: u8 = 0x2B;
pub const T_PARAM_READ: u8 = 0x2C;
pub const T_PARAM_WRITE: u8 = 0x2D;

pub const US_MIN: u16 = 988;
pub const US_MID: u16 = 1500;
pub const US_MAX: u16 = 2012;

pub fn crc8(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in data {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 { (c << 1) ^ 0xD5 } else { c << 1 };
        }
    }
    c
}

/// `[sync][len][type][payload..][crc]`, len counting type + payload + crc.
pub fn frame(sync: u8, typ: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 4);
    v.push(sync);
    v.push((payload.len() + 2) as u8);
    v.push(typ);
    v.extend_from_slice(payload);
    let c = crc8(&v[2..]);
    v.push(c);
    v
}

/// Microseconds (988..2012) to the 11-bit CRSF value (172..1811).
pub fn us_to_crsf(us: u16) -> u16 {
    ((us as i32 - 1500) * 8 / 5 + 992).clamp(172, 1811) as u16
}

pub fn crsf_to_us(v: u16) -> u16 {
    ((v as i32 - 992) * 5 / 8 + 1500).clamp(0, 3000) as u16
}

pub fn pack(ch: &[u16; 16]) -> [u8; 22] {
    let mut out = [0u8; 22];
    let mut bit = 0usize;
    for &v in ch {
        for b in 0..11 {
            if (v >> b) & 1 != 0 {
                out[bit / 8] |= 1 << (bit % 8);
            }
            bit += 1;
        }
    }
    out
}

pub fn unpack(p: &[u8]) -> [u16; 16] {
    let mut ch = [0u16; 16];
    let mut bit = 0usize;
    for v in ch.iter_mut() {
        for b in 0..11 {
            if p.get(bit / 8).is_some_and(|byte| (byte >> (bit % 8)) & 1 != 0) {
                *v |= 1 << b;
            }
            bit += 1;
        }
    }
    ch
}

/// RC channels in microseconds, addressed to the TX module.
pub fn rc_frame(us: &[u16; 16]) -> Vec<u8> {
    frame(ADDR_TX, T_RC_CHANNELS, &pack(&us.map(us_to_crsf)))
}

fn sync_for(dest: u8) -> u8 {
    if dest == ADDR_RX {
        SYNC
    } else {
        ADDR_TX
    }
}

pub fn ping(sync: u8) -> Vec<u8> {
    frame(sync, T_PING, &[ADDR_BROADCAST, ADDR_RADIO])
}

pub fn param_read(dest: u8, idx: u8, chunk: u8) -> Vec<u8> {
    frame(sync_for(dest), T_PARAM_READ, &[dest, ADDR_RADIO, idx, chunk])
}

pub fn param_write(dest: u8, idx: u8, value: u8) -> Vec<u8> {
    frame(sync_for(dest), T_PARAM_WRITE, &[dest, ADDR_RADIO, idx, value])
}

/// Splits a byte stream into CRC-checked frames.
#[derive(Default)]
pub struct Parser {
    buf: Vec<u8>,
}

impl Parser {
    pub fn push(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            // resync on a known address byte
            while let Some(&b) = self.buf.first() {
                if matches!(b, SYNC | ADDR_RADIO | ADDR_RX | ADDR_TX) {
                    break;
                }
                self.buf.remove(0);
            }
            if self.buf.len() < 2 {
                break;
            }
            let len = self.buf[1] as usize;
            if !(2..=62).contains(&len) {
                self.buf.remove(0);
                continue;
            }
            if self.buf.len() < len + 2 {
                break;
            }
            let f: Vec<u8> = self.buf[..len + 2].to_vec();
            if crc8(&f[2..len + 1]) == f[len + 1] {
                self.buf.drain(..len + 2);
                out.push(f);
            } else {
                self.buf.remove(0);
            }
        }
        if self.buf.len() > 4096 {
            self.buf.clear();
        }
        out
    }
}

pub fn frame_type(f: &[u8]) -> u8 {
    f.get(2).copied().unwrap_or(0)
}

/// Payload without sync/len/type/crc.
pub fn payload(f: &[u8]) -> &[u8] {
    if f.len() < 4 {
        return &[];
    }
    &f[3..f.len() - 1]
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LinkStats {
    pub rssi1: i16,
    pub rssi2: i16,
    pub lq: u8,
    pub snr: i8,
    pub power_idx: u8,
}

pub fn link_stats(p: &[u8]) -> Option<LinkStats> {
    if p.len() < 10 {
        return None;
    }
    Some(LinkStats { rssi1: -(p[0] as i16), rssi2: -(p[1] as i16), lq: p[2], snr: p[3] as i8, power_idx: p[6] })
}

pub fn power_mw(idx: u8) -> &'static str {
    match idx {
        0 => "0 mW",
        1 => "10 mW",
        2 => "25 mW",
        3 => "100 mW",
        4 => "500 mW",
        5 => "1000 mW",
        6 => "2000 mW",
        7 => "250 mW",
        8 => "50 mW",
        _ => "—",
    }
}

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub origin: u8,
    pub name: String,
    pub params: u8,
}

/// Payload of 0x29: [dest][origin][name\0][serial 4][hw 4][sw 4][param count][param version]
pub fn device_info(p: &[u8]) -> Option<DeviceInfo> {
    if p.len() < 3 {
        return None;
    }
    let origin = p[1];
    let rest = &p[2..];
    let nul = rest.iter().position(|&b| b == 0)?;
    let name = String::from_utf8_lossy(&rest[..nul]).into_owned();
    let tail = &rest[nul + 1..];
    let params = tail.get(12).copied().unwrap_or(0);
    Some(DeviceInfo { origin, name, params })
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Param {
    pub id: u8,
    pub kind: u8,
    pub name: String,
    pub options: Vec<String>,
    pub value: u8,
    pub info: String,
}

pub const P_TEXT_SELECTION: u8 = 9;
pub const P_INFO: u8 = 12;

fn cstr(data: &[u8], at: &mut usize) -> String {
    let start = (*at).min(data.len());
    let end = data[start..].iter().position(|&b| b == 0).map(|n| start + n).unwrap_or(data.len());
    *at = (end + 1).min(data.len());
    String::from_utf8_lossy(&data[start..end]).into_owned()
}

/// Parses an assembled parameter entry body: [parent][type][name\0]...
pub fn parse_param(id: u8, data: &[u8]) -> Option<Param> {
    if data.len() < 3 {
        return None;
    }
    let kind = data[1] & 0x7F;
    let mut at = 2;
    let name = cstr(data, &mut at);
    let mut p = Param { id, kind, name, options: Vec::new(), value: 0, info: String::new() };
    match kind {
        P_TEXT_SELECTION => {
            let opts = cstr(data, &mut at);
            p.options = opts.split(';').map(|s| s.to_string()).collect();
            p.value = data.get(at).copied().unwrap_or(0);
        }
        P_INFO => p.info = cstr(data, &mut at),
        _ => {}
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_known_frame() {
        // device ping from the handset to everyone
        let f = ping(ADDR_TX);
        assert_eq!(f, vec![0xEE, 0x04, 0x28, 0x00, 0xEA, crc8(&[0x28, 0x00, 0xEA])]);
        assert_eq!(crc8(&[0x28, 0x00, 0xEA]), 0x54);
    }

    #[test]
    fn pack_roundtrip() {
        let mut ch = [992u16; 16];
        ch[2] = 172;
        ch[15] = 1811;
        assert_eq!(unpack(&pack(&ch)), ch);
    }

    #[test]
    fn us_mapping() {
        assert_eq!(us_to_crsf(1500), 992);
        assert_eq!(us_to_crsf(987), 172);
        assert_eq!(us_to_crsf(2012), 1811);
        assert_eq!(crsf_to_us(992), 1500);
    }

    #[test]
    fn parser_splits_and_checks() {
        let a = rc_frame(&[1500; 16]);
        let b = ping(SYNC);
        let mut stream = vec![0x01, 0x02];
        stream.extend(&a);
        stream.extend(&b[..3]);
        let mut p = Parser::default();
        let got = p.push(&stream);
        assert_eq!(got, vec![a.clone()]);
        let got = p.push(&b[3..]);
        assert_eq!(got, vec![b]);
        assert_eq!(frame_type(&a), T_RC_CHANNELS);
        assert_eq!(payload(&a).len(), 22);
    }

    #[test]
    fn parses_selection_param() {
        let mut d = vec![0u8, 9];
        d.extend(b"Auto Start\0Off;On\0");
        d.extend([1, 0, 1, 0]);
        d.extend(b"\0");
        let p = parse_param(7, &d).unwrap();
        assert_eq!(p.name, "Auto Start");
        assert_eq!(p.options, vec!["Off", "On"]);
        assert_eq!(p.value, 1);
    }
}
