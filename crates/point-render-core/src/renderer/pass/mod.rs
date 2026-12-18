pub mod compute_pass;
pub mod gui_pass;

pub trait Pass {
    fn destroy(&self);
}
