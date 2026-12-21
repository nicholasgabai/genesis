//! G2. Bounded registry independent of the physical integration path.
mod composition;
mod environment;
mod equations;
mod evidence;
mod fields;
mod registry;
pub use composition::*;
pub use environment::*;
pub use equations::*;
pub use evidence::*;
pub use fields::*;
pub use registry::*;
mod portable;
pub use portable::*;
mod planning;
pub use planning::*;
mod channels {
    pub mod study;
}
pub mod discovery;
