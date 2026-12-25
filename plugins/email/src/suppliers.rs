//! Our suppliers, one file each. To add one, write its file and put it in the list.

use std::sync::Arc;

use crate::Supplier;

pub mod log;
pub mod sendgrid;
pub mod smtp;

pub(crate) fn ours() -> Vec<Arc<dyn Supplier>> {
    vec![Arc::new(sendgrid::SendGrid), Arc::new(smtp::Smtp), Arc::new(log::Log)]
}
