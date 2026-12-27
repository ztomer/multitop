//! Turning a payload into bytes.
//!
//! The mirror of `decode.rs`, and the two have to be read together: a field
//! added here without its counterpart there does not fail, it shifts every
//! field after it into the wrong slot. That is why `PROTO_VERSION` exists and
//! why `decode` checks it.
//!
//! `Cursor` lives in `decode.rs`: it only ever reads.

use super::{ProtoMode, HEADER_LEN, MAGIC, MAX_PAYLOAD, PROTO_VERSION};
use crate::conv::single;
use crate::docker::Row as DockerRow;
use crate::fetch::FetchSnapshot;
use crate::proto::Payload;
use crate::render::{Snapshot, TempUnit};

#[must_use]
pub fn encode_packet(payload: &Payload) -> Vec<u8> {
    let mode = match payload {
        Payload::Monitor(_) => ProtoMode::Monitor,
        Payload::Docker { .. } | Payload::DockerUnread { .. } => ProtoMode::Docker,
        Payload::Fetch(_) => ProtoMode::Fetch,
        Payload::Exec(_) => ProtoMode::Exec,
        Payload::Hello(_) => ProtoMode::Hello,
    };
    let mut buf = Vec::with_capacity(crate::consts::PACKET_CAPACITY);
    frame(&mut buf, mode, |buf| match payload {
        Payload::Monitor(snap) => encode_snapshot(snap, buf),
        Payload::Docker { host, rows } => encode_docker(host, rows, buf),
        // An empty list with the reason behind it. The reason is left out of a
        // list that was read, whose rows may fill the packet to its last byte.
        // A field added later goes behind it, after an empty reason.
        Payload::DockerUnread { host, why } => {
            encode_docker(host, &[], buf);
            encode_str(why, buf);
        }
        Payload::Fetch(snap) => encode_fetch(snap, buf),
        Payload::Exec(frame) => super::exec_codec::encode_exec(frame, buf),
        Payload::Hello(h) => encode_hello(h, buf),
    });
    buf
}

/// A monitor packet, written into `buf` (cleared first), from a snapshot the
/// caller keeps.
///
/// The same bytes as `encode_packet(&Payload::Monitor(snap.clone()))`, without
/// the clone and without a fresh buffer. The agent encodes one of these every
/// tick, for as long as it runs, and both were churn musl's allocator kept
/// instead of reusing: the clone copied every process name into a
/// fresh `String`, and a fresh buffer grew 512 B -> 16 KiB by doubling, every
/// frame, on a host whose name list fills the frame. A buffer the caller keeps
/// grows only when a frame is bigger than every frame before it.
pub fn encode_monitor_packet_into(snap: &Snapshot, buf: &mut Vec<u8>) {
    frame(buf, ProtoMode::Monitor, |buf| encode_snapshot(snap, buf));
}

/// Header, then whatever `fill` writes, then the header's length set to it,
/// all into `buf`, which is cleared first.
fn frame(buf: &mut Vec<u8>, mode: ProtoMode, fill: impl FnOnce(&mut Vec<u8>)) {
    buf.clear();
    // Header: magic(4) + version(1) + mode(1) + payload_len(2)
    buf.extend_from_slice(MAGIC);
    buf.push(PROTO_VERSION);
    buf.push(mode.as_u8());
    buf.push(0); // payload_len placeholder byte 1
    buf.push(0); // payload_len placeholder byte 2

    let payload_start = buf.len();

    fill(buf);

    // Truncate rather than lie. `as u16` wrapped here, so a payload over 64 KiB
    // wrote a header claiming `len % 65536` -- the reader consumed that many
    // bytes and then parsed the middle of this payload as the next packet's
    // header, failed the magic check, and tore the connection down. A host with
    // enough containers could never show its Docker view.
    //
    // Truncating loses the frame (the decoder cannot parse a cut-off payload and
    // returns None), but the stream stays framed, so the next packet is read
    // correctly. Losing one frame beats losing the connection. The encoders
    // below keep within budget so this is a backstop, not the normal path.
    let payload_len = buf.len() - payload_start;
    let payload_len = if payload_len > MAX_PAYLOAD {
        buf.truncate(payload_start + MAX_PAYLOAD);
        MAX_PAYLOAD
    } else {
        payload_len
    };
    // `payload_len` was clamped to `MAX_PAYLOAD` (`u16::MAX`) just above.
    let len_bytes = u16::try_from(payload_len).unwrap_or(u16::MAX).to_le_bytes();
    buf[6] = len_bytes[0];
    buf[7] = len_bytes[1];
}

fn encode_str(s: &str, buf: &mut Vec<u8>) {
    let bytes = s.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(&bytes[..len as usize]);
}

/// A percent as it travels: a negative is "not measured".
fn encode_pct(pct: Option<f64>, buf: &mut Vec<u8>) {
    buf.extend_from_slice(&single(pct.unwrap_or(-1.0)).to_le_bytes());
}

fn encode_snapshot(snap: &Snapshot, buf: &mut Vec<u8>) {
    encode_str(&snap.host, buf);
    encode_str(&snap.agent_version, buf);
    encode_pct(snap.cpu_pct, buf);
    // Same sentinel the percents and the per-core temperature use: a negative
    // is "not measured", because there is no such thing as a negative clock.
    buf.extend_from_slice(&single(snap.cpu_mhz.unwrap_or(-1.0)).to_le_bytes());

    let num_cores = u16::try_from(snap.cores.len()).unwrap_or(u16::MAX);
    buf.extend_from_slice(&num_cores.to_le_bytes());
    // `.take` so the declared count and the emitted items cannot disagree.
    for &(idx, cpu, temp) in snap.cores.iter().take(num_cores as usize) {
        buf.extend_from_slice(&u16::try_from(idx).unwrap_or(u16::MAX).to_le_bytes());
        encode_pct(cpu, buf);
        let t = single(temp.unwrap_or(-1.0));
        buf.extend_from_slice(&t.to_le_bytes());
    }

    let tu = match snap.temp_unit {
        TempUnit::C => 0u8,
        TempUnit::F => 1u8,
    };
    buf.push(tu);

    buf.extend_from_slice(&snap.mem.total.to_le_bytes());
    buf.extend_from_slice(&snap.mem.used.to_le_bytes());
    buf.extend_from_slice(&snap.disk.total.to_le_bytes());
    buf.extend_from_slice(&snap.disk.used.to_le_bytes());
    buf.extend_from_slice(&single(snap.rx_rate).to_le_bytes());
    buf.extend_from_slice(&single(snap.tx_rate).to_le_bytes());

    let num_procs = u16::try_from(snap.procs.len()).unwrap_or(u16::MAX);
    buf.extend_from_slice(&num_procs.to_le_bytes());
    // `.take` so the declared count and the emitted items cannot disagree —
    // the same guard the cores loop above already had. Without it a snapshot
    // with more than 65_535 processes declared 65_535 and then emitted all of
    // them, and the decoder desynchronised on the surplus. `encode_docker`
    // below documents this exact class ("past 65535 rows the count wrapped");
    // this was the one loop that did not apply it.
    for p in snap.procs.iter().take(num_procs as usize) {
        buf.extend_from_slice(&p.pid.to_le_bytes());
        buf.extend_from_slice(&single(p.cpu).to_le_bytes());
        buf.extend_from_slice(&p.mem.to_le_bytes());
        encode_str(&p.name, buf);
    }

    encode_proc_names(&snap.proc_names, buf);
    buf.extend_from_slice(&single(snap.cpu_temp.unwrap_or(-1.0)).to_le_bytes());
}

fn encode_docker(host: &str, rows: &[DockerRow], buf: &mut Vec<u8>) {
    encode_str(host, buf);
    // The count is written after the rows, because how many fit is not known
    // until they are encoded. Writing `rows.len()` up front and then emitting
    // every row was wrong twice over: past 65535 rows the count wrapped, and
    // past 64 KiB the packet could not describe its own length at all.
    let count_pos = buf.len();
    buf.extend_from_slice(&0u16.to_le_bytes());
    let mut written: u16 = 0;
    for r in rows {
        if written == u16::MAX {
            break;
        }
        let before = buf.len();
        encode_str(&r.name, buf);
        encode_str(&r.status, buf);
        encode_str(&r.image, buf);
        encode_pct(r.cpu_pct, buf);
        encode_str(&r.cpu, buf);
        encode_str(&r.mem, buf);
        buf.extend_from_slice(&r.mem_bytes.unwrap_or(u64::MAX).to_le_bytes());
        if buf.len() - HEADER_LEN > MAX_PAYLOAD {
            // This row does not fit; drop it whole rather than half.
            buf.truncate(before);
            break;
        }
        written += 1;
    }
    buf[count_pos..count_pos + 2].copy_from_slice(&written.to_le_bytes());
}

/// The filter's name list, written last.
///
/// Last on purpose: everything before it is what protocol 3 already sent, so a
/// reader that stops here has still read a whole, correct snapshot. That is
/// what lets `decode_snapshot` gate this field on the version instead of
/// refusing the packet, and refusing Monitor packets is the one thing it must
/// never do -- the mismatch that replaces a stale agent is read out of one.
fn encode_proc_names(names: &[crate::proc_name::ProcName], buf: &mut Vec<u8>) {
    let count_pos = buf.len();
    buf.extend_from_slice(&0u16.to_le_bytes());
    let mut written: u16 = 0;
    for name in names {
        if written == u16::MAX {
            break;
        }
        let before = buf.len();
        encode_str(name, buf);
        if buf.len() - HEADER_LEN > MAX_PAYLOAD {
            // Drop it whole rather than half, the same rule the Docker rows
            // follow. A truncated string here would desynchronise every field
            // after it -- there are none today, and there must be none for
            // this to stay true.
            buf.truncate(before);
            break;
        }
        written += 1;
    }
    buf[count_pos..count_pos + 2].copy_from_slice(&written.to_le_bytes());
}

fn encode_fetch(snap: &FetchSnapshot, buf: &mut Vec<u8>) {
    encode_str(&snap.user_host, buf);
    encode_str(&snap.agent_version, buf);
    encode_str(&snap.os, buf);
    encode_str(&snap.kernel, buf);
    encode_str(&snap.uptime, buf);
    encode_str(&snap.host_model, buf);
    encode_str(&snap.cpu_model, buf);
    encode_str(&snap.memory_str, buf);
    encode_str(&snap.disk_str, buf);
}

fn encode_hello(h: &crate::proto::Hello, buf: &mut Vec<u8>) {
    encode_str(&h.agent_version, buf);
    buf.push(h.proto_version);
    buf.push(h.min_proto_version);
}
