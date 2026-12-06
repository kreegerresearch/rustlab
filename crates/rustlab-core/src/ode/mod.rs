//! Adaptive Runge–Kutta ODE solvers matching MATLAB `ode45` / `ode23`.
//!
//! - `ode45`: Dormand–Prince 5(4) with FSAL and Shampine's order-4 dense
//!   output (Refine=4 default when `tspan` has two elements).
//! - `ode23`: Bogacki–Shampine 3(2) with FSAL (Refine=1 default).
//!
//! Event location uses the dense interpolant and a safeguarded bisection /
//! secant search on each event component.

pub mod dense;
pub mod events;
pub mod rk;

pub use events::{EventHit, EventSpec};
pub use rk::{ode23, ode45, OdeOptions, OdeResult, OdeSolver};
