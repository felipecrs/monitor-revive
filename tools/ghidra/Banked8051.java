// Headless preScript for a banked 8051 image (Keil-style, bank in a port): Banked8051.java <full image>.
// The program holds bank 0. This adds one overlay space per other bank (only the pages that differ
// between banks), names the inter-bank call stubs, and marks the interrupt vectors.
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSpace;
import ghidra.program.model.listing.Function;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.symbol.SourceType;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class Banked8051 extends GhidraScript {
  static final int BANK = 0x10000, PAGE = 0x100, STRIDE = 0x13;
  // MOV A,P1; ANL A,#0x1F; SWAP A; RR A; PUSH ACC: start of each switch routine.
  static final int[] SWITCH = {0xE5, 0x90, 0x54, 0x1F, 0xC4, 0x03, 0xC0, 0xE0};

  byte[] rom;
  AddressSpace base;

  int at(int off) { return rom[off] & 0xFF; }

  boolean isSwitch(int off) {
    for (int i = 0; i < SWITCH.length; i++) if (at(off + i) != SWITCH[i]) return false;
    return true;
  }

  @Override
  public void run() throws Exception {
    rom = Files.readAllBytes(new File(getScriptArgs()[0]).toPath());
    int banks = rom.length / BANK;
    Memory mem = currentProgram.getMemory();
    base = currentProgram.getAddressFactory().getDefaultAddressSpace();
    // It marks Keil's pointer helpers as never returning, which cuts their callers short.
    setAnalysisOption(currentProgram, "Non-Returning Functions - Discovered", "false");

    boolean[] common = new boolean[BANK / PAGE];
    for (int p = 0; p < common.length; p++) {
      common[p] = true;
      for (int b = 1; b < banks && common[p]; b++)
        common[p] = Arrays.equals(rom, p * PAGE, (p + 1) * PAGE, rom, b * BANK + p * PAGE, b * BANK + (p + 1) * PAGE);
    }

    AddressSpace[] space = new AddressSpace[banks];
    space[0] = base;
    for (int b = 1; b < banks; b++) {
      for (int p = 0; p < common.length;) {
        if (common[p]) { p++; continue; }
        int q = p;
        while (q < common.length && !common[q]) q++;
        int lo = p * PAGE, len = (q - p) * PAGE;
        ByteArrayInputStream in = new ByteArrayInputStream(rom, b * BANK + lo, len);
        MemoryBlock block;
        if (space[b] == null) {
          block = mem.createInitializedBlock(String.format("bank%02d", b), base.getAddress(lo), in, len, monitor, true);
          space[b] = block.getStart().getAddressSpace();
        } else {
          block = mem.createInitializedBlock(String.format("bank%02d_%04x", b, lo), space[b].getAddressInThisSpaceOnly(lo), in, len, monitor, false);
        }
        block.setExecute(true);
        p = q;
      }
    }

    Map<Integer, Integer> switches = new HashMap<>();
    for (int o = 0; o < BANK - STRIDE * banks; o++) {
      if (!isSwitch(o)) continue;
      for (int n = 0; n < banks && isSwitch(o + n * STRIDE); n++) switches.put(o + n * STRIDE, n);
      break;
    }
    println("Banked8051: " + banks + " banks, " + switches.size() + " switch routines");

    for (int v : new int[] {0x0, 0x3, 0xB, 0x13, 0x1B, 0x23, 0x2B}) {
      if (at(v) != 0x02) continue; // only vectors that hold an LJMP
      currentProgram.getSymbolTable().addExternalEntryPoint(base.getAddress(v));
      disassemble(base.getAddress(v));
      createFunction(base.getAddress(v), String.format("vector_%02x", v));
    }

    // MOV DPTR,#target ; LJMP switch_n  ->  a thunk to bank n's function at target.
    List<int[]> stubs = new ArrayList<>();
    for (int o = 0; o < BANK - 6; o++)
      if (at(o) == 0x90 && at(o + 3) == 0x02) {
        Integer bank = switches.get(at(o + 4) << 8 | at(o + 5));
        if (bank != null) stubs.add(new int[] {o, bank, at(o + 1) << 8 | at(o + 2)});
      }
    for (int[] s : stubs) {
      Address to = common[s[2] / PAGE] ? base.getAddress(s[2]) : space[s[1]].getAddressInThisSpaceOnly(s[2]);
      disassemble(to);
      Function target = getFunctionAt(to);
      if (target == null) target = createFunction(to, String.format("b%02d_%04x", s[1], s[2]));
      disassemble(base.getAddress(s[0]));
      Function stub = getFunctionAt(base.getAddress(s[0]));
      if (stub == null) stub = createFunction(base.getAddress(s[0]), null);
      if (target != null && stub != null && !stub.equals(target)) stub.setThunkedFunction(target);
    }
    println("Banked8051: " + stubs.size() + " inter-bank stubs");
  }
}
