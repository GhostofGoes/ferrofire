#!/usr/bin/env python3
"""Read or write one Modbus/TCP register. Standard library only.

  modbus-read.py input   ADDRESS MIN MAX           read an input register (function 4)
  modbus-read.py holding ADDRESS MIN MAX           read a holding register (function 3)
  modbus-read.py holding ADDRESS MIN MAX RAW       write RAW (0..65535) to a holding register (function 6)

MIN and MAX are the register's <min-value> and <max-value> in config.xml; the raw 16-bit value is scaled back over them.
"""
import socket
import struct
import sys

HOST, PORT = "127.0.0.1", 1502

kind, address, lo, hi = sys.argv[1], int(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4])
if len(sys.argv) > 5:
    function, raw = 6, int(sys.argv[5])
    pdu = struct.pack(">BHH", function, address, raw)
else:
    function = 4 if kind == "input" else 3
    pdu = struct.pack(">BHH", function, address, 1)  # one register

with socket.create_connection((HOST, PORT), timeout=3) as s:
    # MBAP header: transaction 1, protocol 0, length, unit 1
    s.sendall(struct.pack(">HHHB", 1, 0, len(pdu) + 1, 1) + pdu)
    reply = s.recv(256)[7:]  # drop the MBAP header
if reply[0] & 0x80:
    sys.exit(f"Modbus exception {reply[1]}")
if function == 6:
    raw = struct.unpack(">H", reply[3:5])[0]
    verb = "wrote"
else:
    raw = struct.unpack(">H", reply[2:4])[0]
    verb = "read"
print(f"{verb} {kind} register {address}: raw {raw}, value {lo + raw / 65535 * (hi - lo):.2f}")
