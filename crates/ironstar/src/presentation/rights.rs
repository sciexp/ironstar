//! What a key of ours may be allowed. The log keeps these names permanently.

use ironstar_door::KeyNeeds;

/// To see lists, workspaces, queries and runs.
pub const READ: KeyNeeds = KeyNeeds::Right("read");
/// To change lists, workspaces and settings.
pub const CHANGE: KeyNeeds = KeyNeeds::Right("change");
/// To begin queries and analyses, which can take long, and to stop them.
pub const COMPUTE: KeyNeeds = KeyNeeds::Right("compute");
