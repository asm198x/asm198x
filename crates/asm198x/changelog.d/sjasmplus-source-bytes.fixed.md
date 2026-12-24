- **SjASMPlus source that is not UTF-8.** A file saved in Latin-1 or a code
  page now assembles, and each byte in a string stays the byte that was in the
  file, as in SjASMPlus. One `©` in a comment was enough to have the file
  refused. `assemble_sjasmplus_bytes` and `assemble_sjasmplus_next_bytes` take
  a program as bytes ([#1312](https://github.com/asm198x/asm198x/pull/1312)).
