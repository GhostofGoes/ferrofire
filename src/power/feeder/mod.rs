//! The IEEE 8500 class of feeder: an unbalanced distribution network read from the file `tools/dss-export` has OpenDSS
//! write, assembled into one complex Y and solved natively. `file` is the format and its reader, `solve` the network
//! solve and `tags` the model's tag set in pybennu's scheme.

pub mod file;
pub mod solve;
pub mod tags;

pub use file::{assemble, read, FeederFile};
pub use solve::{load_current, Network, ITER_CAP, TOL};
pub use tags::Feeder;
