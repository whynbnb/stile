//! Minimal, allocation-light DNS wire-format helpers.
//!
//! Stile only needs to (a) parse the question of an incoming query and
//! (b) synthesise a response that carries either a fake-IP answer or an error.
//! A full resolver is deliberately out of scope: real resolution happens either
//! at the upstream proxy (fake-IP + domain forwarding) or is tunnelled to a
//! remote resolver (DNS-over-TCP through the proxy).

use std::net::IpAddr;

pub const TYPE_A: u16 = 1;
pub const TYPE_AAAA: u16 = 28;
pub const CLASS_IN: u16 = 1;

pub const RCODE_NOERROR: u8 = 0;
pub const RCODE_SERVFAIL: u8 = 2;
pub const RCODE_NXDOMAIN: u8 = 3;

const HEADER_LEN: usize = 12;
const FLAG_QR: u16 = 0x8000;
const FLAG_RD: u16 = 0x0100;
const FLAG_RA: u16 = 0x0080;

/// A parsed DNS question.
#[derive(Debug, Clone)]
pub struct Query {
    pub id: u16,
    pub flags: u16,
    /// Fully-qualified name without the trailing dot.
    pub name: String,
    pub qtype: u16,
    pub qclass: u16,
    /// Byte offset just past the question section in the original message.
    pub question_end: usize,
}

/// Parse the first question of a DNS message. Returns `None` for malformed or
/// non-query input.
pub fn parse_query(buf: &[u8]) -> Option<Query> {
    if buf.len() < HEADER_LEN {
        return None;
    }
    let id = u16::from_be_bytes([buf[0], buf[1]]);
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    let qdcount = u16::from_be_bytes([buf[4], buf[5]]);
    if qdcount != 1 {
        return None;
    }
    // Ignore responses and non-standard opcodes (opcode is bits 11..14).
    if flags & FLAG_QR != 0 || flags & 0x7800 != 0 {
        return None;
    }
    let (name, off) = parse_name(buf, HEADER_LEN)?;
    if off + 4 > buf.len() {
        return None;
    }
    let qtype = u16::from_be_bytes([buf[off], buf[off + 1]]);
    let qclass = u16::from_be_bytes([buf[off + 2], buf[off + 3]]);
    Some(Query {
        id,
        flags,
        name,
        qtype,
        qclass,
        question_end: off + 4,
    })
}

/// Parse a (possibly compressed) domain name starting at `off`.
/// Returns the dotted name and the offset just past the name in the *original*
/// stream (compression pointers do not advance the returned offset).
fn parse_name(buf: &[u8], mut off: usize) -> Option<(String, usize)> {
    let mut labels: Vec<&[u8]> = Vec::new();
    let mut end = off;
    let mut jumped = false;
    let mut hops = 0usize;

    loop {
        if off >= buf.len() {
            return None;
        }
        let len = buf[off] as usize;
        if len == 0 {
            if !jumped {
                end = off + 1;
            }
            break;
        }
        if len & 0xC0 == 0xC0 {
            if off + 1 >= buf.len() {
                return None;
            }
            let ptr = ((len & 0x3F) << 8) | buf[off + 1] as usize;
            if !jumped {
                end = off + 2;
                jumped = true;
            }
            hops += 1;
            if hops > 32 || ptr >= buf.len() {
                return None;
            }
            off = ptr;
            continue;
        }
        if len > 63 || off + 1 + len > buf.len() {
            return None;
        }
        labels.push(&buf[off + 1..off + 1 + len]);
        off += 1 + len;
        if labels.len() > 127 {
            return None;
        }
    }

    let name = labels
        .iter()
        .map(|l| String::from_utf8_lossy(l).into_owned())
        .collect::<Vec<_>>()
        .join(".");
    Some((name, end))
}

/// Build a DNS response echoing `query`'s question and carrying `answers`.
pub fn build_response(query: &[u8], q: &Query, answers: &[IpAddr], ttl: u32) -> Vec<u8> {
    let mut out =
        Vec::with_capacity(HEADER_LEN + (q.question_end - HEADER_LEN) + answers.len() * 16);
    out.extend_from_slice(&q.id.to_be_bytes());
    let flags = FLAG_QR | FLAG_RA | (q.flags & FLAG_RD);
    out.extend_from_slice(&flags.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // qdcount
    out.extend_from_slice(&(answers.len() as u16).to_be_bytes()); // ancount
    out.extend_from_slice(&0u16.to_be_bytes()); // nscount
    out.extend_from_slice(&0u16.to_be_bytes()); // arcount
    out.extend_from_slice(&query[HEADER_LEN..q.question_end]);

    for ip in answers {
        // 0xC00C points at the question name (offset 12).
        out.extend_from_slice(&[0xC0, 0x0C]);
        let (qtype, rdlen, rdata): (u16, u16, Vec<u8>) = match ip {
            IpAddr::V4(v4) => (TYPE_A, 4, v4.octets().to_vec()),
            IpAddr::V6(v6) => (TYPE_AAAA, 16, v6.octets().to_vec()),
        };
        out.extend_from_slice(&qtype.to_be_bytes());
        out.extend_from_slice(&CLASS_IN.to_be_bytes());
        out.extend_from_slice(&ttl.to_be_bytes());
        out.extend_from_slice(&rdlen.to_be_bytes());
        out.extend_from_slice(&rdata);
    }
    out
}

/// Build a DNS error response (no answers).
pub fn build_error(query: &[u8], q: &Query, rcode: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(q.question_end);
    out.extend_from_slice(&q.id.to_be_bytes());
    let flags = FLAG_QR | FLAG_RA | (q.flags & FLAG_RD) | (rcode as u16 & 0x0F);
    out.extend_from_slice(&flags.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&query[HEADER_LEN..q.question_end]);
    out
}

/// Frame a DNS message for DNS-over-TCP (RFC 1035 §4.2.2).
pub fn tcp_frame(msg: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(msg.len() + 2);
    out.extend_from_slice(&(msg.len() as u16).to_be_bytes());
    out.extend_from_slice(msg);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn query_for(name: &str, qtype: u16) -> Vec<u8> {
        let mut m = vec![0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            m.push(label.len() as u8);
            m.extend_from_slice(label.as_bytes());
        }
        m.push(0);
        m.extend_from_slice(&qtype.to_be_bytes());
        m.extend_from_slice(&CLASS_IN.to_be_bytes());
        m
    }

    #[test]
    fn parses_question() {
        let q = parse_query(&query_for("example.com", TYPE_A)).unwrap();
        assert_eq!(q.name, "example.com");
        assert_eq!(q.qtype, TYPE_A);
        assert_eq!(q.id, 0x1234);
    }

    #[test]
    fn builds_a_record() {
        let raw = query_for("example.com", TYPE_A);
        let q = parse_query(&raw).unwrap();
        let resp = build_response(
            &raw,
            &q,
            &[IpAddr::V4(Ipv4Addr::new(198, 18, 0, 1))],
            600,
        );
        assert_eq!(resp[0..2], [0x12, 0x34]);
        assert_eq!(u16::from_be_bytes([resp[6], resp[7]]), 1); // ancount
                                                               // answer rdata is the last 4 bytes
        assert_eq!(&resp[resp.len() - 4..], &[198, 18, 0, 1]);
    }
}
