# Water coefficients

Every constant in `src/model/diagram/fluid.rs` that a water block publishes, with its source and head convention.
Verification claim: the code computes these equations; plant fidelity is not claimed.

| Constant | Value | Unit | Source | Head convention | Validity |
|---|---|---|---|---|---|
| `G` | 9.81 | m/s2 | standard gravity (rounded) | n/a | assumption: rounded standard value |
| `RHO` | 1000 | kg/m3 | fresh water near 4-20 C | n/a | assumption: temperature effect under 0.2% |
| `H_LIN` | 0.01 | m | numerical device, no source | head difference below which flow is linear in head | assumption: keeps explicit integration from chattering at equal levels; the 1 cm segment bounds the stability check |
| weir `cw` | `CD_BROAD * (2/3) * sqrt(2g/3)` = 1.6197 (SI) | m^0.5/s | USBR Water Measurement Manual, ch. 2, eq. 2-38/2-39: `Q = Cd (2/3) sqrt(2g/3) L H1^1.5`, so `cw = 1.705 * Cd` | total head `H1` above the crest, approach velocity neglected (ferrofire's pools have no velocity head) | broad crest. Two lengths: `L_w` is the crest width across the flow (ferrofire's `length`); `L_c` is the crest length along the flow, used only in `H1/L_c`. Assumed operating point `H1/L_c` = 0.2 |
| `CD_BROAD` | 0.95 | - | Bos (1985), `Cd = 0.93 + 0.10 H1/L_c`, at the assumed `H1/L_c = 0.2` (found quoted in a web summary; Bos's text and its stated `H1/L` range were not opened: **unverified range**). The USBR chapter gives no numeric `Cd` range | as weir | unverified; the formula's `H1/L_c` range was not found. Read in this pass and not containing it: ILRI Pub. 20 (1976 ed., edepot.wur.nl/333324; rectangular-profile weir sec. 4.4.2 p. 146 gives basic `Cd = 0.848` on the `2/3 sqrt(2g/3)` form for 0.08 <= h1/L <= 0.33) and Clemmens et al. 2001 (edepot.wur.nl/82325). Needs the 1985 thesis or the 1989 edition (ferrofire-yqa stays open for this) |
| spillway `cd` | 0.61 | - | USBR Water Measurement Manual, ch. 9, eq. 9-1b/9-2: free flow under a gate, full contraction, about +/-2-3% (verified from the chapter text: ch. 9 sec. 5 gives `Cd = 0.61, as determined experimentally` for eq. 9-1b; sec. 8 gives eq. 9-2 `Q = 0.61 (1+0.15r) a sqrt(2gh)` for suppressed contraction, about +/-3.0 percent, and says it can be used for sluice gates; sec. 4 item 13 gives the free-flow head as upstream surface to the centre of the opening. The `+/-2-3%` earlier quoted was loose: the chapter states +/-3.0 percent) | head from the upstream water surface to the centre of the opening: `ha - crest - opening/2` | gate lip under water, `ha - crest > opening`. Below that the law is outside its range; ferrofire keeps the flow continuous and non-decreasing, but zero until `ha > crest + opening/2` (dead band: an open gate with water between the sill and its centreline publishes nothing). A below-lip regime is a follow-up bead |
| turbine `eta` | 0.9 | - | assumption: typical large Francis/Kaplan peak efficiency, no source cited | `dh = ha - hb` | assumption |
| valve `cv` | user (required) | m3/s per sqrt(m) | `cv = Cd * A * sqrt(2g)`; not a US Cv or Kv | `dh = ha - hb` | no default |
| miter gate `cv_open` | user (required) | m3/s per sqrt(m) | as valve | `dh = ha - hb` | no default |

Ogee spillways (C about 2.15 SI at design head, EM 1110-2-1603) are not a ferrofire block; not read.
