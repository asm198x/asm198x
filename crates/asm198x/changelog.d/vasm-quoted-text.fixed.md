- **Quoted text in the vasm dialect** follows vasm. Single quotes now work
  for text, as in `dc.b 'Hello',0`. A doubled quote stands for one, and a
  backslash is an ordinary character. Outside a `dc.b`, up to four characters
  make one number: `dc.w "AB"` used to write two words, and now writes one
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
