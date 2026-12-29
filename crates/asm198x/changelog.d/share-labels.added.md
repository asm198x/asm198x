- **`asm198x share`**, or `share_symbols`, lets a program for one processor use
  the labels of a program for another. It reads the debug file of a Mega
  Drive's Z80 program and writes an include file with its labels at the
  addresses the 68000 sees. The file is ordinary source, so other assemblers
  can read it too. The Mega Drive is the only machine so far
  ([#1375](https://github.com/asm198x/asm198x/pull/1375)).
