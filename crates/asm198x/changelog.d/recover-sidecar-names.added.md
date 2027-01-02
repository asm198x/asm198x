- **Recovered source can use the program's own names.** `disasm --recover
  --sidecar program.debug198x` names labels, variables and hardware addresses
  as the original source did, and takes the load address from the sidecar.
  Inside your `--code` ranges it also keeps tables, text and padding as data
  where the sidecar shows they can't be instructions. The library has
  `RecoveryOptions::debug` ([#504](https://github.com/asm198x/asm198x/issues/504)).
