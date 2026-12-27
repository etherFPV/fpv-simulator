//! Lecture d'une radio USB ou d'une manette, étalonnage et voies.
//!
//! La logique est pure et se teste sans appareil : [`Calibration`], [`Mapper`],
//! [`CalibrationWizard`]. Seuls [`list_devices`] et [`RadioThread`] parlent au système.

mod assembler;
mod calibration;
mod defaults;
mod device;
mod link;
mod mapper;
mod raw;
mod shared;
mod thread;
mod wizard;

pub use calibration::{Aux, AxisCal, Calibration, CalibrationError, Switch};
pub use defaults::default_calibration;
pub use device::{AxisInfo, DeviceChoice, DeviceId, DeviceInfo, choose_device, list_devices};
pub use mapper::{ArmBlock, Mapper, Owner, OwnerRefusal, ResumeBlock, ResumeCountdown};
pub use raw::{AXIS_COUNT, BUTTON_COUNT, RawState};
pub use shared::RadioStatus;
pub use thread::RadioThread;
pub use wizard::{CalibrationWizard, WizardError, WizardStep};

/// Indice de la voie d'armement (AUX1) dans les 16 voies.
pub const ARM_CHANNEL: usize = 4;
