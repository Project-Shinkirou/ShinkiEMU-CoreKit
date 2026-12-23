# Portable core formats

`afs::index` reads archive entries in original index order. `psp::usrdir` selects a candidate data root using a title-specific predicate.

`psp::boot::read` takes the resolved USRDIR and a byte limit. It reads the adjacent SYSDIR/BOOT.BIN without executing it. Use `psp::boot::Image::parse` for plain little-endian ELF32 data. The borrowed segments expose file-backed PT_LOAD contents. `Image::at` limits a virtual-address lookup to one segment and the requested byte count. Validate string terminators, encoding, table shapes and title-specific bounds in the consuming core. Relocation, zero-filled memory and encrypted containers are unsupported.
