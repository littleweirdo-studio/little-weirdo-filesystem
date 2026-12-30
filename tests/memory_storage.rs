#[cfg(test)]
mod unit_tests {
    extern crate alloc;
    use alloc::vec::Vec;

    use embedded_storage::{ReadStorage, Storage};
    use little_weirdo_filesystem::memory_storage::{MemoryError, MemoryStorage};

    #[test]
    fn test_memory_storage_read_write() {
        let mut storage = MemoryStorage::new(0x100000);

        let write_data = b"Hello, world!";

        match storage.write(0, write_data) {
            Ok(_) => {}
            Err(e) => panic!("Write operation failed {:?}", e),
        }

        let mut read_buffer: Vec<u8> = alloc::vec![0; write_data.len()];
        match storage.read(0, &mut read_buffer) {
            Ok(_) => {
                assert_eq!(read_buffer.as_slice(), write_data);
            }
            Err(e) => panic!("Read operation failed {:?}", e),
        }
    }

    #[test]
    fn test_memory_storage_capacity() {
        let storage = MemoryStorage::new(0x100000);
        assert_eq!(storage.capacity(), 0x100000);
    }

    #[test]
    fn test_memory_storage_rejects_out_of_bounds_access() {
        let mut storage = MemoryStorage::new(4);
        assert!(matches!(storage.write(u32::MAX, b"x"), Err(MemoryError)));
        assert!(matches!(storage.read(3, &mut [0u8; 2]), Err(MemoryError)));
        assert!(matches!(storage.load(b"too many bytes"), Err(MemoryError)));
    }

    #[test]
    fn test_load_mock_data() {
        let mut storage = MemoryStorage::new(0x100000);
        let mock_data = include_bytes!("./mock-data/filesystem_mock0.bin");
        storage.load(mock_data).unwrap();
        assert_eq!(storage.dump(), mock_data.as_slice());
    }
}
