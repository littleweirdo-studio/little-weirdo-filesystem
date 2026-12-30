//! In-memory storage backend for tests and examples.

extern crate alloc;
use alloc::vec::Vec;
use core::fmt;
use embedded_storage::{ReadStorage, Storage};

/// A fixed-capacity storage backend backed by a `Vec<u8>`.
pub struct MemoryStorage {
    internal_memory: Vec<u8>,
}

/// Error returned when a [`MemoryStorage`] operation is out of bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryError;

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("memory storage access is out of bounds")
    }
}

impl MemoryStorage {
    /// Creates a storage backend with `size` zeroed bytes.
    #[must_use]
    pub fn new(size: usize) -> Self {
        MemoryStorage {
            internal_memory: alloc::vec![0; size],
        }
    }

    /// Returns the current contents of the storage.
    #[must_use]
    pub fn dump(&self) -> &[u8] {
        self.internal_memory.as_slice()
    }

    /// Replaces the storage contents with `payload`.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError`] when `payload` is larger than the storage capacity.
    pub fn load(&mut self, payload: &[u8]) -> Result<(), MemoryError> {
        if payload.len() > self.internal_memory.len() {
            return Err(MemoryError);
        }
        self.internal_memory[..payload.len()].copy_from_slice(payload);
        Ok(())
    }

    fn checked_range(&self, offset: u32, len: usize) -> Result<(usize, usize), MemoryError> {
        let start = usize::try_from(offset).map_err(|_| MemoryError)?;
        let end = start.checked_add(len).ok_or(MemoryError)?;
        if end > self.internal_memory.len() {
            return Err(MemoryError);
        }
        Ok((start, end))
    }
}

impl ReadStorage for MemoryStorage {
    type Error = MemoryError;

    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
        let (start, end) = self.checked_range(offset, bytes.len())?;
        bytes.copy_from_slice(&self.internal_memory[start..end]);
        Ok(())
    }

    fn capacity(&self) -> usize {
        self.internal_memory.len()
    }
}

impl Storage for MemoryStorage {
    fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
        let (start, end) = self.checked_range(offset, bytes.len())?;
        self.internal_memory[start..end].copy_from_slice(bytes);
        Ok(())
    }
}
