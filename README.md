```text
 ⡇ ⡇⢹⠁⢹⠁⡇ ⣏⡉ ⡇⢸⣏⡉⡇⣏⡱⡏⢱⡎⢱
 ⠧⠤⠇⠸ ⠸ ⠧⠤⠧⠤ ⠟⠻⠧⠤⠇⠇⠱⠧⠜⠣⠜
 filesystem
```

A Rust #no-std simple filesystem for embedded devices.

> [!CAUTION]
> This crate changes often. The maintainer makes breaking changes frequently, features are incomplete, and the API is not stable yet. Update your code when you upgrade. Have fun!

> [!IMPORTANT]
> **Hi Squeaky Things** can happen at any time. _Little Weirdo_ is ready to squeak, squuuueak, squeeeeeaak, squeaaaaaaaaak!

## Description

Little Weirdo Filesystem is a lightweight, no-std compatible filesystem for embedded systems. It stores key-value pairs in fixed-size blocks and chains blocks when a value is larger than one block. Keys are 32-bit unsigned integers limited to 999.

## How to use it

Add the crate to your Cargo.toml:
```toml
[dependencies]
little-weirdo-filesystem = "0.3.0"
embedded-storage = "0.3"  # Ensure you have embedded-storage
```

Import and use the filesystem:

```rust
use little_weirdo_filesystem::{memory_storage::MemoryStorage, WeirdoFileSystem};

// MemoryStorage is a test backend; pass your own embedded storage implementation instead.
let size = 1024 * 1024;
let storage = MemoryStorage::new(size);
let size = u32::try_from(size).unwrap();
let mut fs = WeirdoFileSystem::new(storage, 0, size).unwrap();

// Format the filesystem (optional, but recommended for new storage)
fs.format().unwrap();

// Write a key-value pair
let key = 42;
let value = b"Hello, Weirdo!";
fs.write_key_value(key, value).unwrap();

// Read the value back
let mut buffer = [0u8; 1024];
let size = fs.read_key_value(key, &mut buffer).unwrap();
let read_value = &buffer[..size as usize];
assert_eq!(read_value, value);
```

## Performance

Performance depends on the underlying storage. Reads and writes touch multiple blocks for chained values. The maintainer has not benchmarked the crate yet.

## Hardware

- [Little Squeaky Machine Hardware](https://github.com/littleweirdo-studio/little-squeaky-machine-hardware) holds the reference hardware.
- [Hi Squeaky Things](https://www.littlweirdo.nl) is the project page.

<img src="https://www.hi-squeaky-things.nl/web/image/1400-5c54f567/Jouw%20alineatekst%20%281%29.webp" width="300">

## Credits

- [Small Braille ASCII Font](https://patorjk.com/software/taag/#p=display&f=Small+Braille&t=LITTLE+WEIRDO&x=rainbow1&v=1&h=1&w=80&we=false)
