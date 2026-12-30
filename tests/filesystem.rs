#[cfg(test)]
mod unit_tests {
    use little_weirdo_filesystem::WeirdoFileSystem;
    use little_weirdo_filesystem::memory_storage::MemoryStorage;

    #[test]
    fn full_last_chunk_terminates_and_full_storage_rejects_writes() {
        use little_weirdo_filesystem::{BLOCK_SIZE, PAYLOAD_SIZE, WeirdoFileSystemError};

        let size = usize::from(BLOCK_SIZE) * 2;
        let mut filesystem =
            WeirdoFileSystem::new(MemoryStorage::new(size), 0, size as u32).unwrap();
        filesystem.format().unwrap();
        let payload = vec![42; PAYLOAD_SIZE * 2];
        filesystem.write_key_value(42, &payload).unwrap();
        let mut readback = vec![0; payload.len()];
        assert_eq!(
            filesystem.read_key_value(42, &mut readback).unwrap() as usize,
            payload.len()
        );
        assert_eq!(readback, payload);
        assert!(matches!(
            filesystem.write_key_value(43, b"x"),
            Err(WeirdoFileSystemError::OutOfSpace)
        ));
        assert!(matches!(
            filesystem.read_key_value(42, &mut [0; 1]),
            Err(WeirdoFileSystemError::BufferTooSmall)
        ));
    }

    #[test]
    fn write_rejects_empty_payloads_and_duplicate_keys() {
        use little_weirdo_filesystem::WeirdoFileSystemError;

        let size = 0x100000;
        let mut filesystem =
            WeirdoFileSystem::new(MemoryStorage::new(size), 0, size as u32).unwrap();
        filesystem.format().unwrap();

        assert!(matches!(
            filesystem.write_key_value(1, b""),
            Err(WeirdoFileSystemError::EmptyPayload)
        ));
        filesystem.write_key_value(1, b"value").unwrap();
        assert!(matches!(
            filesystem.write_key_value(1, b"other"),
            Err(WeirdoFileSystemError::KeyAlreadyExists)
        ));
    }

    #[test]
    fn test_fs_storage_read_write() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        let payload = include_bytes!("./mock-data/mock0.bin");
        let size = payload.len();

        filesystem.write_key_value(1, payload).unwrap();

        let mut buffer: [u8; 2042] = [0; 2042];
        let size_of_value = filesystem.read_key_value(1, &mut buffer).unwrap();
        assert_eq!(size_of_value, size as u32);
        assert_eq!(&buffer[..size_of_value as usize], payload);
    }

    #[test]
    fn test_fs_free_blocks() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        let payload = include_bytes!("./mock-data/mock0.bin");
        filesystem.write_key_value(1, payload).unwrap();
        filesystem.write_key_value(2, payload).unwrap();
        filesystem.write_key_value(3, payload).unwrap();
        let free_blocks = filesystem.amount_of_free_blocks();
        assert_eq!(free_blocks, 509);
        filesystem.build_cache().unwrap();
        let free_blocks = filesystem.amount_of_free_blocks();
        assert_eq!(free_blocks, 509);
    }

    #[test]
    fn test_fs_chunking() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        let payload = include_bytes!("./mock-data/mock1.bin");
        filesystem.write_key_value(800, payload).unwrap();
        filesystem.write_key_value(801, payload).unwrap();

        let mut buffer: [u8; 30_000] = [0; 30_000];
        let size_of_value = filesystem.read_key_value(800, &mut buffer).unwrap();
        let free_blocks = filesystem.amount_of_free_blocks();
        assert_eq!(free_blocks, 486);
        assert_eq!(size_of_value, payload.len() as u32);
        assert_eq!(payload, &buffer[..size_of_value as usize]);
    }

    #[test]
    fn test_size_of_key() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        let payload = include_bytes!("./mock-data/mock1.bin");
        filesystem.write_key_value(800, payload).unwrap();

        assert_eq!(
            filesystem.size_of_key_value(800).unwrap(),
            payload.len() as u32
        );
    }

    #[test]
    fn test_replace_key_value_updates_existing_value_without_allocating_blocks() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        filesystem.write_key_value(100, b"old patch").unwrap();
        filesystem.write_key_value(101, b"neighbor").unwrap();
        let free_blocks_before = filesystem.amount_of_free_blocks();

        filesystem.replace_key_value(100, b"updated patch").unwrap();

        let mut value = [0u8; 32];
        let bytes_read = filesystem.read_key_value(100, &mut value).unwrap() as usize;
        assert_eq!(&value[..bytes_read], b"updated patch");
        let bytes_read = filesystem.read_key_value(101, &mut value).unwrap() as usize;
        assert_eq!(&value[..bytes_read], b"neighbor");
        assert_eq!(filesystem.amount_of_free_blocks(), free_blocks_before);
    }

    #[test]
    fn test_replace_key_value_rejects_a_different_block_count() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        filesystem.write_key_value(100, b"small patch").unwrap();
        let oversized = vec![0u8; 2043];
        assert!(matches!(
            filesystem.replace_key_value(100, &oversized),
            Err(little_weirdo_filesystem::WeirdoFileSystemError::ValueSizeMismatch)
        ));
    }

    #[test]
    fn test_fs_chunking_larger_than_32kb() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        let payload = include_bytes!("./mock-data/mock2.bin");
        filesystem.write_key_value(800, payload).unwrap();

        let mut buffer: [u8; 300_000] = [0; 300_000];
        let size_of_value = filesystem.read_key_value(800, &mut buffer).unwrap();
        assert_eq!(size_of_value, payload.len() as u32);
        assert_eq!(payload, &buffer[..size_of_value as usize]);
    }

    #[test]
    fn test_fs_format() {
        let storage = MemoryStorage::new(0x100000);
        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();
        filesystem.format().unwrap();

        let payload = include_bytes!("./mock-data/mock0.bin");
        filesystem.write_key_value(1, payload).unwrap();
        filesystem.write_key_value(2, payload).unwrap();
        filesystem.write_key_value(3, payload).unwrap();
        let free_blocks = filesystem.amount_of_free_blocks();
        assert_eq!(free_blocks, 509);
        filesystem.format().unwrap();
        let free_blocks = filesystem.amount_of_free_blocks();
        assert_eq!(free_blocks, 512);
    }

    #[test]
    fn test_retrieve_elements() {
        use little_weirdo_filesystem::WeirdoFileSystemError;

        let mut storage = MemoryStorage::new(0x100000);
        let mock_data = include_bytes!("./mock-data/filesystem_mock0.bin");
        storage.load(mock_data).unwrap();

        let mut filesystem: WeirdoFileSystem<MemoryStorage> =
            WeirdoFileSystem::new(storage, 0, 0x100000).unwrap();

        let mut buffer: [u8; 1200] = [0; 1200];
        let result = filesystem.read_key_value(700, &mut buffer);
        assert!(matches!(result, Err(WeirdoFileSystemError::KeyNotFound)));
    }
}
