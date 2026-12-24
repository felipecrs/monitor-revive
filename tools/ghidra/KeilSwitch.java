// Keil C51's ?C?CCASE: "LCALL helper" followed by {target, case} entries, 00 00, default target.
// Run as preScript with "pre" (keeps the tables from being disassembled) and as postScript with "post"
// (makes each case a function and notes the case values).
import ghidra.app.cmd.function.CreateFunctionCmd;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.data.ArrayDataType;
import ghidra.program.model.data.ByteDataType;
import ghidra.program.model.listing.FlowOverride;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.mem.MemoryBlock;
import java.util.LinkedHashSet;

public class KeilSwitch extends GhidraScript {
  // POP DPH; POP DPL; MOV R0,A; CLR A; MOVC A,@A+DPTR; JNZ
  static final byte[] HELPER = {(byte) 0xD0, (byte) 0x83, (byte) 0xD0, (byte) 0x82, (byte) 0xF8, (byte) 0xE4, (byte) 0x93, 0x70};

  // A code address as seen from `from`: its own bank if that bank holds it, else the common area.
  Address code(Address from, int off) {
    Address a = from.getAddressSpace().getAddressInThisSpaceOnly(off);
    return currentProgram.getMemory().contains(a) ? a : currentProgram.getAddressFactory().getDefaultAddressSpace().getAddress(off);
  }

  int word(Address a) throws Exception {
    return (getByte(a) & 0xFF) << 8 | (getByte(a.add(1)) & 0xFF);
  }

  @Override
  public void run() throws Exception {
    boolean post = getScriptArgs()[0].equals("post");
    Address helper = currentProgram.getMemory().findBytes(currentProgram.getMinAddress(), HELPER, null, true, monitor);
    if (helper == null) { println("KeilSwitch: no helper found"); return; }
    byte[] call = {0x12, (byte) (helper.getOffset() >> 8), (byte) helper.getOffset()};

    int sites = 0;
    for (MemoryBlock block : currentProgram.getMemory().getBlocks()) {
      if (!block.isExecute() && !block.getStart().getAddressSpace().getName().equals("CODE")) continue;
      byte[] b = new byte[(int) block.getSize()];
      block.getBytes(block.getStart(), b);
      for (int i = 0; i + 3 < b.length; i++) {
        if (b[i] != call[0] || b[i + 1] != call[1] || b[i + 2] != call[2]) continue;
        Address site = block.getStart().add(i), table = site.add(3), p = table;
        var targets = new LinkedHashSet<Address>();
        var cases = new StringBuilder("switch cases:");
        for (int n = 0; n < 64 && word(p) != 0; n++, p = p.add(3)) {
          Address t = code(site, word(p));
          targets.add(t);
          cases.append(String.format(" 0x%02x->%s", getByte(p.add(2)) & 0xFF, t));
        }
        Address dflt = code(site, word(p.add(2)));
        targets.add(dflt);
        cases.append(" default->").append(dflt);
        int len = (int) p.add(4).subtract(table);
        sites++;
        if (!post) {
          clearListing(table, table.add(len - 1));
          createData(table, new ArrayDataType(ByteDataType.dataType, len, 1));
          continue;
        }
        Instruction ins = getInstructionAt(site);
        if (ins == null) { disassemble(site); ins = getInstructionAt(site); }
        if (ins == null) continue;
        // Forcing a jump table here crashes the decompiler, so each case is its own function.
        ins.setFlowOverride(FlowOverride.CALL_RETURN);
        for (Address t : targets) {
          disassemble(t);
          if (getFunctionAt(t) == null) createFunction(t, "case_" + t.toString().replace("::", "_").replace(":", "_"));
        }
        setPreComment(site, cases.toString());
        println(site + " " + cases);
        Function f = getFunctionContaining(site);
        if (f != null) CreateFunctionCmd.fixupFunctionBody(currentProgram, f, monitor);
      }
    }
    println("KeilSwitch: helper at " + helper + ", " + sites + " tables (" + (post ? "post" : "pre") + ")");
  }
}
