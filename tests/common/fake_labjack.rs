//! A fake LabJack T4 for the hardware-in-the-loop tests: a Modbus TCP server on 127.0.0.1 (never any other address) with the
//! T4's register map, so a client is tested against the layout of the real device and nothing ever touches hardware.
//!
//! The map is LabJack's published Modbus map for the T-series (https://support.labjack.com/docs/modbus-map-t-series-datasheet,
//! and the `ljm_constants.json` that ships with LJM): `AIN#(0:13)` FLOAT32 at 0, 2, 4 ... (read only); `DAC#(0:1)` FLOAT32 at
//! 1000, 1002 (read and write); `DIO#(0:22)` UINT16 at 2000 + n (read and write), where FIO4 to FIO7 of the T4 are DIO4 to DIO7,
//! so 2004 to 2007. A float32 is two registers, the high word first (`ljm_constants.json` lists the device as big endian). Reads
//! work through function 3 and 4 alike; writes through 6 and 16 (the T4 has no coils). A request for another register answers
//! exception 2, for another function exception 1. Only AIN0 to AIN3, DAC0, DAC1 and FIO4 to FIO7 exist here. The map page is
//! rendered by script, so these addresses are the implementer's reading of it and of the `ljm_constants.json` names, not a
//! machine check against the live page.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const AIN: u16 = 0;
const DAC: u16 = 1000;
const FIO4: u16 = 2004;

#[derive(Default)]
struct Shared {
    regs: Mutex<BTreeMap<u16, u16>>,
    stop: AtomicBool,
    silent: AtomicBool,
    /// Bumped by `reset_connections`: a connection of an older generation closes.
    generation: AtomicU64,
    writes: AtomicUsize,
    accepts: AtomicUsize,
}

pub struct FakeT4 {
    port: u16,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

fn put_f32(regs: &mut BTreeMap<u16, u16>, addr: u16, x: f32) {
    let b = x.to_bits();
    regs.insert(addr, (b >> 16) as u16);
    regs.insert(addr + 1, b as u16);
}

fn get_f32(regs: &BTreeMap<u16, u16>, addr: u16) -> f64 {
    let (hi, lo) = (regs[&addr], regs[&(addr + 1)]);
    f64::from(f32::from_bits(u32::from(hi) << 16 | u32::from(lo)))
}

impl FakeT4 {
    pub fn start() -> FakeT4 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let port = l.local_addr().unwrap().port();
        let shared = Arc::new(Shared::default());
        {
            let mut r = shared.regs.lock().unwrap();
            for i in 0..4 {
                put_f32(&mut r, AIN + 2 * i, 0.0);
            }
            for i in 0..2 {
                put_f32(&mut r, DAC + 2 * i, 0.0);
            }
            for i in 0..4 {
                r.insert(FIO4 + i, 0);
            }
        }
        let s = shared.clone();
        let thread = std::thread::spawn(move || {
            let mut conns = vec![];
            while !s.stop.load(SeqCst) {
                match l.accept() {
                    Ok((c, _)) => {
                        s.accepts.fetch_add(1, SeqCst);
                        let s = s.clone();
                        conns.push(std::thread::spawn(move || serve(c, s)));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(2)),
                }
            }
            conns.into_iter().for_each(|c| {
                let _ = c.join();
            });
        });
        FakeT4 {
            port,
            shared,
            thread: Some(thread),
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// AIN`i` (0 to 3) reads `volts` (as a float32).
    pub fn set_ain(&self, i: u16, volts: f64) {
        assert!(i < 4);
        put_f32(
            &mut self.shared.regs.lock().unwrap(),
            AIN + 2 * i,
            volts as f32,
        );
    }

    /// FIO`i` (4 to 7) reads `on`.
    pub fn set_fio(&self, i: u16, on: bool) {
        assert!((4..8).contains(&i));
        self.shared
            .regs
            .lock()
            .unwrap()
            .insert(FIO4 + i - 4, u16::from(on));
    }

    /// The register at `addr` (any of the fake's registers).
    pub fn raw(&self, addr: u16) -> u16 {
        self.shared.regs.lock().unwrap()[&addr]
    }

    /// Set the register at `addr`, which must exist.
    pub fn set_raw(&self, addr: u16, v: u16) {
        *self.shared.regs.lock().unwrap().get_mut(&addr).unwrap() = v;
    }

    /// What DAC`i` (0 or 1) holds, in volts.
    pub fn dac(&self, i: u16) -> f64 {
        assert!(i < 2);
        get_f32(&self.shared.regs.lock().unwrap(), DAC + 2 * i)
    }

    /// What FIO`i` (4 to 7) holds.
    pub fn fio_out(&self, i: u16) -> bool {
        assert!((4..8).contains(&i));
        self.shared.regs.lock().unwrap()[&(FIO4 + i - 4)] != 0
    }

    /// How many write requests (function 5, 6, 15 or 16) were answered.
    pub fn writes(&self) -> usize {
        self.shared.writes.load(SeqCst)
    }

    /// How many connections were accepted.
    pub fn accepts(&self) -> usize {
        self.shared.accepts.load(SeqCst)
    }

    /// `true`: connections are accepted and requests read, and nothing is ever answered.
    pub fn silent(&self, on: bool) {
        self.shared.silent.store(on, SeqCst);
    }

    /// Close every open connection (a device that restarted); new ones are accepted as before.
    pub fn reset_connections(&self) {
        self.shared.generation.fetch_add(1, SeqCst);
    }
}

impl Drop for FakeT4 {
    fn drop(&mut self) {
        self.shared.stop.store(true, SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn serve(mut c: TcpStream, s: Arc<Shared>) {
    let gen = s.generation.load(SeqCst);
    c.set_nonblocking(false).unwrap();
    c.set_read_timeout(Some(Duration::from_millis(10))).unwrap();
    let mut buf: Vec<u8> = vec![];
    let mut chunk = [0u8; 512];
    while !s.stop.load(SeqCst) && s.generation.load(SeqCst) == gen {
        match c.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
        // one frame: transaction id, protocol id, length, unit, then the PDU
        while buf.len() >= 7 && buf.len() >= 6 + usize::from(u16::from_be_bytes([buf[4], buf[5]])) {
            let len = usize::from(u16::from_be_bytes([buf[4], buf[5]]));
            let frame: Vec<u8> = buf.drain(..6 + len).collect();
            if s.silent.load(SeqCst) {
                continue;
            }
            let pdu = answer(&s, &frame[7..]);
            let mut r = frame[..4].to_vec();
            r.extend(((pdu.len() + 1) as u16).to_be_bytes());
            r.push(frame[6]);
            r.extend(pdu);
            if c.write_all(&r).is_err() {
                return;
            }
        }
    }
}

fn exception(fc: u8, code: u8) -> Vec<u8> {
    vec![fc | 0x80, code]
}

fn writable(addr: u16) -> bool {
    (DAC..DAC + 4).contains(&addr) || (FIO4..FIO4 + 4).contains(&addr)
}

fn answer(s: &Shared, pdu: &[u8]) -> Vec<u8> {
    let fc = pdu[0];
    let word = |i: usize| u16::from_be_bytes([pdu[i], pdu[i + 1]]);
    let mut regs = s.regs.lock().unwrap();
    match fc {
        3 | 4 if pdu.len() == 5 => {
            let (start, qty) = (word(1), word(3));
            let got: Option<Vec<u16>> = (0..qty).map(|k| regs.get(&(start + k)).copied()).collect();
            match got {
                Some(v) if (1..=125).contains(&qty) => {
                    let mut r = vec![fc, (qty * 2) as u8];
                    r.extend(v.iter().flat_map(|x| x.to_be_bytes()));
                    r
                }
                _ => exception(fc, 2),
            }
        }
        6 if pdu.len() == 5 => {
            let addr = word(1);
            if !writable(addr) {
                return exception(fc, 2);
            }
            regs.insert(addr, word(3));
            s.writes.fetch_add(1, SeqCst);
            pdu.to_vec()
        }
        16 if pdu.len() >= 6 && pdu.len() == 6 + usize::from(pdu[5]) => {
            let (start, qty) = (word(1), word(3));
            if usize::from(qty) * 2 != usize::from(pdu[5]) || !(0..qty).all(|k| writable(start + k))
            {
                return exception(fc, 2);
            }
            for k in 0..qty {
                regs.insert(start + k, word(6 + 2 * usize::from(k)));
            }
            s.writes.fetch_add(1, SeqCst);
            pdu[..5].to_vec()
        }
        3 | 4 | 6 | 16 => exception(fc, 3),
        _ => exception(fc, 1),
    }
}
