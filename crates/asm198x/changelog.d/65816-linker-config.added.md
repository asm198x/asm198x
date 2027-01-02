- **`--dialect 65816` takes a linker configuration.** `-C project.cfg` links the
  program in banks, as `--dialect ca65 --cpu 65816` already did. Without `-C` it
  still writes a flat binary ([#610](https://github.com/asm198x/asm198x/issues/610)).
