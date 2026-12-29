//! Native OLE drag-out.
//!
//! Implemented in a later step; the UI falls back to copy + paste when this
//! returns false.

use crate::DragPayload;

pub fn start_drag(_payload: &DragPayload) -> bool {
    false
}
