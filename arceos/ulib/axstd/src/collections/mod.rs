//! Allocating collections, including a small no_std hash table.
pub use alloc::collections::*;
mod hashmap;
pub use hashmap::HashMap;
