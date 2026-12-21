#![forbid(unsafe_code)]
pub mod admission;
pub mod experiments;
pub mod kernel;
pub mod math;
pub mod matter;
pub mod physics;
pub type Result<T> = std::result::Result<T, &'static str>;
pub fn finite(x: f64) -> Result<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err("numerical failure")
    }
}
pub fn positive(x: f64) -> Result<f64> {
    if finite(x)? > 0. {
        Ok(x)
    } else {
        Err("expected positive value")
    }
}
pub(crate) fn buffer<T>(n: usize) -> Result<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| "allocation failed")?;
    Ok(v)
}
pub mod chemistry;
pub mod dark;
pub mod knowledge;
pub mod spectral;
pub mod universe;
