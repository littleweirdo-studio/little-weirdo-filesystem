#![no_std]
#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

use core::fmt;
use embedded_storage::{ReadStorage, Storage};
extern crate alloc;

pub mod memory_storage;

/// A simple filesystem implementation using embedded storage.
///
/// It stores key-value pairs in fixed-size blocks. Values larger than one
/// block are split and chained across multiple blocks.
pub struct WeirdoFileSystem<T>
where
    T: Storage,
{
    /// The storage backend that holds the filesystem blocks.
    pub storage: T,
    offset: u32,
    size: u32,
    used_blocks: u32,
    total_blocks: u32,
    block_size: u16,
    payload_size: u16,
}

/// Errors returned by filesystem operations.
///
/// The type parameter carries the error returned by the storage backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WeirdoFileSystemError<E = ()> {
    /// The payload is larger than the supported value size.
    PayloadTooLarge,
    /// The requested key does not exist.
    KeyNotFound,
    /// The key is greater than `999`.
    KeyTooLarge,
    /// The key already exists in the filesystem.
    KeyAlreadyExists,
    /// Writing or replacing a value with an empty payload is not supported.
    EmptyPayload,
    /// The replacement value uses a different number of blocks than the stored value.
    ValueSizeMismatch,
    /// The storage backend returned an error.
    StorageError(E),
    /// The filesystem has no free blocks for the value.
    OutOfSpace,
    /// The caller-provided buffer is too small for the stored value.
    BufferTooSmall,
    /// A block address overflowed the 32-bit address space.
    AddressOverflow,
}

impl<E: fmt::Display> fmt::Display for WeirdoFileSystemError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PayloadTooLarge => f.write_str("payload is too large"),
            Self::KeyNotFound => f.write_str("key not found"),
            Self::KeyTooLarge => f.write_str("key is too large"),
            Self::KeyAlreadyExists => f.write_str("key already exists"),
            Self::EmptyPayload => f.write_str("payload is empty"),
            Self::ValueSizeMismatch => f.write_str("value size mismatch"),
            Self::StorageError(error) => write!(f, "storage error: {error}"),
            Self::OutOfSpace => f.write_str("filesystem is out of space"),
            Self::BufferTooSmall => f.write_str("buffer is too small"),
            Self::AddressOverflow => f.write_str("block address overflow"),
        }
    }
}

// Block structure: 2048 bytes total
// [0] = 'E' (Empty) / 'O' (Occupied)
// [1..5] = key (u32)
// [5..7] = size of this chunk (u16)
// [7..11] = key of next block in chain (u32, 0xFFFF if end)
// [11..15] = size of value (u32)
// [15..] = payload (max 2033 bytes)

/// Status of a block in the filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockStatus {
    /// The block is free and can be allocated.
    Empty = 'E' as isize,
    /// The block contains stored data.
    Occupied = 'O' as isize,
}

// Offsets within each block
const OFFSET_BLOCK_STATUS: u8 = 0x00;
const OFFSET_ADDRESS_KEY: u8 = 0x01;
const OFFSET_ADDRESS_SIZE: u8 = 0x05;
const OFFSET_ADDRESS_NEXT: u8 = 0x07;
const OFFSET_VALUE_SIZE: u8 = 0x0B;
const OFFSET_ADDRESS_PAYLOAD: u8 = 0x0F;
const MAX_KEY_ID: u32 = 999;
/// Size of one filesystem block in bytes.
pub const BLOCK_SIZE: u16 = 2048;
/// Maximum payload size stored in one block in bytes.
pub const PAYLOAD_SIZE: usize = BLOCK_SIZE as usize - OFFSET_ADDRESS_PAYLOAD as usize;

fn add_offset<E>(address: u32, offset: u8) -> Result<u32, WeirdoFileSystemError<E>> {
    address
        .checked_add(u32::from(offset))
        .ok_or(WeirdoFileSystemError::AddressOverflow)
}

impl<T> WeirdoFileSystem<T>
where
    T: Storage,
{
    /// Creates a new `WeirdoFileSystem` with the given storage, offset, and size.
    ///
    /// The constructor scans the blocks to find the first empty block and
    /// builds the internal block cache.
    ///
    /// # Errors
    ///
    /// Returns [`WeirdoFileSystemError::AddressOverflow`] when the configured
    /// offset and size exceed the 32-bit address space, or
    /// [`WeirdoFileSystemError::StorageError`] when reading a block fails.
    pub fn new(
        storage: T,
        offset: u32,
        size: u32,
    ) -> Result<Self, WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        offset
            .checked_add(size)
            .ok_or(WeirdoFileSystemError::AddressOverflow)?;
        let mut filesystem = Self {
            storage,
            offset,
            size,
            used_blocks: 0,
            total_blocks: 0,
            block_size: BLOCK_SIZE,
            payload_size: BLOCK_SIZE - OFFSET_ADDRESS_PAYLOAD as u16,
        };
        filesystem.build_cache()?;
        Ok(filesystem)
    }

    /// Formats the filesystem by marking all blocks as empty.
    ///
    /// Rebuilds the block cache after writing the empty markers.
    ///
    /// # Errors
    ///
    /// Returns [`WeirdoFileSystemError::StorageError`] when reading or writing
    /// a block fails.
    pub fn format(&mut self) -> Result<(), WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        for block in 0..self.total_blocks {
            let address = self.block_address(block)?;
            let status_address = add_offset(address, OFFSET_BLOCK_STATUS)?;
            self.storage
                .write(status_address, &[BlockStatus::Empty as u8])
                .map_err(WeirdoFileSystemError::StorageError)?;
        }
        self.build_cache()
    }

    /// Scans blocks to find the first empty block and updates the block cache.
    ///
    /// # Errors
    ///
    /// Returns [`WeirdoFileSystemError::StorageError`] when reading a block fails.
    pub fn build_cache(&mut self) -> Result<(), WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        self.used_blocks = 0;
        self.total_blocks = self.size / u32::from(self.block_size);
        for block in 0..self.total_blocks {
            let address = self.block_address(block)?;
            let mut block_status = [0u8; 1];
            self.storage
                .read(add_offset(address, OFFSET_BLOCK_STATUS)?, &mut block_status)
                .map_err(WeirdoFileSystemError::StorageError)?;
            if block_status[0] == BlockStatus::Empty as u8 {
                return Ok(());
            }
            self.used_blocks = self
                .used_blocks
                .checked_add(1)
                .ok_or(WeirdoFileSystemError::AddressOverflow)?;
        }
        Ok(())
    }

    /// Returns the number of occupied blocks.
    #[must_use]
    pub fn amount_of_used_blocks(&self) -> u32 {
        self.used_blocks
    }

    /// Returns the number of free blocks.
    #[must_use]
    pub fn amount_of_free_blocks(&self) -> u32 {
        self.total_blocks - self.used_blocks
    }

    /// Returns the total number of blocks in the filesystem.
    #[must_use]
    pub fn total_blocks(&self) -> u32 {
        self.total_blocks
    }

    /// Returns the stored size of a value in bytes, or `0` when the key is absent.
    ///
    /// # Errors
    ///
    /// Returns [`WeirdoFileSystemError::KeyTooLarge`] when the key is greater
    /// than `999`, or [`WeirdoFileSystemError::StorageError`] when reading
    /// storage fails.
    pub fn size_of_key_value(
        &mut self,
        key: u32,
    ) -> Result<u32, WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        if key > MAX_KEY_ID {
            return Err(WeirdoFileSystemError::KeyTooLarge);
        }
        let (found, found_block_address) = self.contains_key(key)?;
        if !found {
            return Ok(0);
        }
        let mut stored_size_of_value = [0u8; 4];
        self.storage
            .read(
                add_offset(found_block_address, OFFSET_VALUE_SIZE)?,
                &mut stored_size_of_value,
            )
            .map_err(WeirdoFileSystemError::StorageError)?;
        Ok(u32::from_le_bytes(stored_size_of_value))
    }

    /// Writes a new key-value pair to the filesystem.
    ///
    /// Splits the payload into chunks and chains blocks when the value spans
    /// multiple blocks.
    ///
    /// # Errors
    ///
    /// Returns [`WeirdoFileSystemError::KeyTooLarge`] when the key is greater
    /// than `999`, [`WeirdoFileSystemError::EmptyPayload`] when the payload is
    /// empty, [`WeirdoFileSystemError::KeyAlreadyExists`] when the key already
    /// exists, [`WeirdoFileSystemError::OutOfSpace`] when the value does not
    /// fit, or [`WeirdoFileSystemError::StorageError`] when a storage operation
    /// fails.
    pub fn write_key_value(
        &mut self,
        key: u32,
        payload: &[u8],
    ) -> Result<(), WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        if key > MAX_KEY_ID {
            return Err(WeirdoFileSystemError::KeyTooLarge);
        }
        if payload.is_empty() {
            return Err(WeirdoFileSystemError::EmptyPayload);
        }
        if self.contains_key(key)?.0 {
            return Err(WeirdoFileSystemError::KeyAlreadyExists);
        }

        let payload_len =
            u32::try_from(payload.len()).map_err(|_| WeirdoFileSystemError::PayloadTooLarge)?;
        let chunk_count = u32::try_from(payload.chunks(usize::from(self.payload_size)).len())
            .map_err(|_| WeirdoFileSystemError::OutOfSpace)?;
        if chunk_count > self.amount_of_free_blocks() {
            return Err(WeirdoFileSystemError::OutOfSpace);
        }

        let mut block_key: u32 = key;
        for (index, block) in payload.chunks(usize::from(self.payload_size)).enumerate() {
            let empty_block_address = self.block_address(self.used_blocks)?;
            if index == 0 {
                self.storage
                    .write(
                        add_offset(empty_block_address, OFFSET_VALUE_SIZE)?,
                        &payload_len.to_le_bytes(),
                    )
                    .map_err(WeirdoFileSystemError::StorageError)?;
            }
            self.storage
                .write(
                    add_offset(empty_block_address, OFFSET_BLOCK_STATUS)?,
                    &[BlockStatus::Occupied as u8],
                )
                .map_err(WeirdoFileSystemError::StorageError)?;
            self.storage
                .write(
                    add_offset(empty_block_address, OFFSET_ADDRESS_KEY)?,
                    &block_key.to_le_bytes(),
                )
                .map_err(WeirdoFileSystemError::StorageError)?;
            let chunk_len =
                u16::try_from(block.len()).map_err(|_| WeirdoFileSystemError::PayloadTooLarge)?;
            self.storage
                .write(
                    add_offset(empty_block_address, OFFSET_ADDRESS_SIZE)?,
                    &chunk_len.to_le_bytes(),
                )
                .map_err(WeirdoFileSystemError::StorageError)?;

            let is_last_block = (index + 1)
                .checked_mul(usize::from(self.payload_size))
                .is_none_or(|end| end >= payload.len());
            if is_last_block {
                self.storage
                    .write(
                        add_offset(empty_block_address, OFFSET_ADDRESS_NEXT)?,
                        &0xFFFFu32.to_le_bytes(),
                    )
                    .map_err(WeirdoFileSystemError::StorageError)?;
            } else {
                block_key = block_key
                    .checked_add(1000)
                    .ok_or(WeirdoFileSystemError::AddressOverflow)?;
                self.storage
                    .write(
                        add_offset(empty_block_address, OFFSET_ADDRESS_NEXT)?,
                        &block_key.to_le_bytes(),
                    )
                    .map_err(WeirdoFileSystemError::StorageError)?;
            }

            self.storage
                .write(
                    add_offset(empty_block_address, OFFSET_ADDRESS_PAYLOAD)?,
                    block,
                )
                .map_err(WeirdoFileSystemError::StorageError)?;
            self.used_blocks = self
                .used_blocks
                .checked_add(1)
                .ok_or(WeirdoFileSystemError::AddressOverflow)?;
        }

        Ok(())
    }

    /// Replaces an existing value without allocating additional blocks.
    ///
    /// The new value must use the same number of blocks as the existing value.
    /// Each block is rewritten as a whole so storage backends that erase sectors
    /// can preserve neighboring blocks during the update.
    ///
    /// # Errors
    ///
    /// Returns [`WeirdoFileSystemError::KeyTooLarge`] when the key is greater
    /// than `999`, [`WeirdoFileSystemError::KeyNotFound`] when the key does not
    /// exist, [`WeirdoFileSystemError::EmptyPayload`] when the payload is empty,
    /// [`WeirdoFileSystemError::ValueSizeMismatch`] when the new value needs a
    /// different number of blocks, or [`WeirdoFileSystemError::StorageError`]
    /// when a storage operation fails.
    pub fn replace_key_value(
        &mut self,
        key: u32,
        payload: &[u8],
    ) -> Result<(), WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        if key > MAX_KEY_ID {
            return Err(WeirdoFileSystemError::KeyTooLarge);
        }
        if payload.is_empty() {
            return Err(WeirdoFileSystemError::EmptyPayload);
        }

        let (found, first_block_address) = self.contains_key(key)?;
        if !found {
            return Err(WeirdoFileSystemError::KeyNotFound);
        }
        let payload_len =
            u32::try_from(payload.len()).map_err(|_| WeirdoFileSystemError::PayloadTooLarge)?;

        let required_blocks = payload.len().div_ceil(usize::from(self.payload_size));
        let mut block_addresses = alloc::vec::Vec::new();
        let mut block_address = first_block_address;
        loop {
            block_addresses.push(block_address);
            let mut next_key_bytes = [0u8; 4];
            self.storage
                .read(
                    add_offset(block_address, OFFSET_ADDRESS_NEXT)?,
                    &mut next_key_bytes,
                )
                .map_err(WeirdoFileSystemError::StorageError)?;
            let next_key = u32::from_le_bytes(next_key_bytes);
            if next_key == 0xFFFF {
                break;
            }

            let (found, next_block_address) = self.contains_key(next_key)?;
            let used_blocks = usize::try_from(self.used_blocks)
                .map_err(|_| WeirdoFileSystemError::AddressOverflow)?;
            if !found || block_addresses.len() >= used_blocks {
                return Err(WeirdoFileSystemError::KeyNotFound);
            }
            block_address = next_block_address;
        }

        if required_blocks != block_addresses.len() {
            return Err(WeirdoFileSystemError::ValueSizeMismatch);
        }

        let mut payload_offset = 0;
        for (index, block_address) in block_addresses.into_iter().enumerate() {
            let chunk_end = (payload_offset + usize::from(self.payload_size)).min(payload.len());
            let chunk = &payload[payload_offset..chunk_end];
            let mut block = [0u8; BLOCK_SIZE as usize];
            self.storage
                .read(block_address, &mut block)
                .map_err(WeirdoFileSystemError::StorageError)?;

            if index == 0 {
                let value_size_offset = usize::from(OFFSET_VALUE_SIZE);
                block[value_size_offset..value_size_offset + 4]
                    .copy_from_slice(&payload_len.to_le_bytes());
            }
            let size_offset = usize::from(OFFSET_ADDRESS_SIZE);
            let chunk_len =
                u16::try_from(chunk.len()).map_err(|_| WeirdoFileSystemError::PayloadTooLarge)?;
            block[size_offset..size_offset + 2].copy_from_slice(&chunk_len.to_le_bytes());
            let next_offset = usize::from(OFFSET_ADDRESS_NEXT);
            if index + 1 == required_blocks {
                block[next_offset..next_offset + 4].copy_from_slice(&0xFFFFu32.to_le_bytes());
            } else {
                let index =
                    u32::try_from(index).map_err(|_| WeirdoFileSystemError::AddressOverflow)?;
                let next_key = index
                    .checked_add(1)
                    .and_then(|step| step.checked_mul(1000))
                    .and_then(|step| key.checked_add(step))
                    .ok_or(WeirdoFileSystemError::AddressOverflow)?;
                block[next_offset..next_offset + 4].copy_from_slice(&next_key.to_le_bytes());
            }
            let payload_start = usize::from(OFFSET_ADDRESS_PAYLOAD);
            block[payload_start..payload_start + chunk.len()].copy_from_slice(chunk);
            self.storage
                .write(block_address, &block)
                .map_err(WeirdoFileSystemError::StorageError)?;

            payload_offset = chunk_end;
        }

        Ok(())
    }

    /// Reads a value for the given key into the provided buffer.
    ///
    /// Reassembles the value from chained blocks and returns the number of
    /// bytes written into the buffer.
    ///
    /// # Errors
    ///
    /// Returns [`WeirdoFileSystemError::KeyTooLarge`] when the key is greater
    /// than `999`, [`WeirdoFileSystemError::KeyNotFound`] when the key does not
    /// exist, [`WeirdoFileSystemError::BufferTooSmall`] when the buffer cannot
    /// hold the value, or [`WeirdoFileSystemError::StorageError`] when reading
    /// storage fails.
    pub fn read_key_value(
        &mut self,
        key: u32,
        value: &mut [u8],
    ) -> Result<u32, WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        if key > MAX_KEY_ID {
            return Err(WeirdoFileSystemError::KeyTooLarge);
        }

        let (found, found_block_address) = self.contains_key(key)?;
        if !found {
            return Err(WeirdoFileSystemError::KeyNotFound);
        }

        let mut block_address = found_block_address;
        let mut payload_size: usize = 0;
        let mut stored_size = [0u8; 2];
        let mut next_key = [0u8; 4];
        loop {
            self.storage
                .read(
                    add_offset(block_address, OFFSET_ADDRESS_SIZE)?,
                    &mut stored_size,
                )
                .map_err(WeirdoFileSystemError::StorageError)?;
            let chunk_size = usize::from(u16::from_le_bytes(stored_size));
            let chunk_end = payload_size
                .checked_add(chunk_size)
                .ok_or(WeirdoFileSystemError::BufferTooSmall)?;
            if chunk_size > usize::from(self.payload_size) || chunk_end > value.len() {
                return Err(WeirdoFileSystemError::BufferTooSmall);
            }
            self.storage
                .read(
                    add_offset(block_address, OFFSET_ADDRESS_PAYLOAD)?,
                    &mut value[payload_size..chunk_end],
                )
                .map_err(WeirdoFileSystemError::StorageError)?;
            self.storage
                .read(
                    add_offset(block_address, OFFSET_ADDRESS_NEXT)?,
                    &mut next_key,
                )
                .map_err(WeirdoFileSystemError::StorageError)?;

            payload_size = chunk_end;
            let retrieved_next_key = u32::from_le_bytes(next_key);
            if retrieved_next_key == 0xFFFF {
                break;
            }

            let (found, next_block_address) = self.contains_key(retrieved_next_key)?;
            if !found {
                return Err(WeirdoFileSystemError::KeyNotFound);
            }
            block_address = next_block_address;
        }

        u32::try_from(payload_size).map_err(|_| WeirdoFileSystemError::BufferTooSmall)
    }

    /// Checks whether a key exists and returns the address of its first block.
    fn contains_key(
        &mut self,
        key: u32,
    ) -> Result<(bool, u32), WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        for block in 0..self.used_blocks {
            let block_address = self.block_address(block)?;
            let mut stored_key = [0u8; 4];
            self.storage
                .read(
                    add_offset(block_address, OFFSET_ADDRESS_KEY)?,
                    &mut stored_key,
                )
                .map_err(WeirdoFileSystemError::StorageError)?;
            if stored_key == key.to_le_bytes() {
                return Ok((true, block_address));
            }
        }
        Ok((false, 0))
    }

    /// Returns the address of the block at the given block index.
    fn block_address(
        &self,
        block: u32,
    ) -> Result<u32, WeirdoFileSystemError<<T as ReadStorage>::Error>> {
        block
            .checked_mul(u32::from(self.block_size))
            .and_then(|delta| self.offset.checked_add(delta))
            .ok_or(WeirdoFileSystemError::AddressOverflow)
    }
}
