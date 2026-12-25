// Makes tests/references/tia-stella.txt's numbers: plays a list of writes to the TIA's sound
// registers through Stella's own AudioChannel, whose sound is checked against real consoles.
//
//   curl -O https://raw.githubusercontent.com/stella-emu/stella/7.0/src/emucore/tia/AudioChannel.cxx  (and .hxx)
//   printf '#pragma once\n#include <cstdint>\n#include <iostream>\nusing std::cerr;\nusing uInt8=uint8_t;\n' > bspf.hxx
//   printf '#pragma once\n#include "bspf.hxx"\nstruct Serializer{void putByte(uInt8){}void putBool(bool){}uInt8 getByte(){return 0;}bool getBool(){return false;}};\n' > Serializer.hxx
//   printf '#pragma once\n#include "Serializer.hxx"\nstruct Serializable{virtual ~Serializable()=default;virtual bool save(Serializer&)const=0;virtual bool load(Serializer&)=0;};\n' > Serializable.hxx
//   g++ -std=c++20 -I. tia_harness.cpp AudioChannel.cxx -o tia_harness
//   TIA_LISTS=<dir> cargo test --release --test tia_stella     (writes <dir>/schedule.txt and program.txt)
//   ./tia_harness < <dir>/schedule.txt
//
// Each line of the list is "steps register value": the write comes after that many sound clocks.
// The last line is "steps end". One FNV-1a hash is printed for each 4,096 clocks.
#include "AudioChannel.hxx"
#include <cstdio>
#include <string>

int main() {
  AudioChannel ch[2];
  ch[0].reset();
  ch[1].reset();
  unsigned long long done = 0, at;
  char what[16];
  uint64_t h = 0xcbf29ce484222325ull;
  auto run = [&](unsigned long long to) {
    for (; done < to;) {
      for (auto& c : ch) { c.phase0(); c.phase1(); }
      h = (h ^ (ch[0].actualVolume() + ch[1].actualVolume())) * 0x100000001b3ull;
      if (++done % 4096 == 0) { printf("block %016llx\n", (unsigned long long)h); h = 0xcbf29ce484222325ull; }
    }
  };
  while (scanf("%llu %15s", &at, what) == 2) {
    run(at);
    if (std::string(what) == "end") return 0;
    int reg = std::stoi(what), v;
    if (scanf("%d", &v) != 1) return 1;
    auto& c = ch[(reg - 0x15) & 1];
    if (reg < 0x17) c.audc(v); else if (reg < 0x19) c.audf(v); else c.audv(v);
  }
}
