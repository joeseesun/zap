//! Source-scanning checks for the application's architecture and test harness.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

mod host;
mod limits;
mod lists;
mod paths;
mod source;
mod stability;
mod stores;

use host::standard_clock_reads;
use limits::{owner_parameter_functions, root_call_sites, struct_fields, ui_parameter_functions};
use lists::*;
use paths::*;
use source::*;
