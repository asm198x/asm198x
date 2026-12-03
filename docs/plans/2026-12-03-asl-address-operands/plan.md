# Reject invalid ASL addresses and displacements

1. Reproduce all 48 #1151 verdicts and probe valid bounds with native ASL.
2. Check unsigned memory addresses and indexed offsets on 6800 and signed
   pointer displacements on SC/MP. Keep 6800 immediates, SC/MP literal E,
   and the existing SC/MP bare-target page-relative behaviour.
3. Check unsigned LWPI and LIMI words on TMS9900, and unsigned direct,
   indexed and I/O operands on both Z8000 modes. Preserve their signed
   immediate and based-displacement forms.
4. Remove the #1151 waivers, add boundary tests, and check both accepted
   and rejected inputs against the native bytes and verdicts.
