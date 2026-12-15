// Writes the decompiled C of every function of the current program to one
// text file, for reading engines without the GUI.
//
// Usage (headless):
//   analyzeHeadless <project dir> <project> -import <binary> \
//     -scriptPath re/ghidra -postScript DumpDecompiled.java <output dir>
// The output is <output dir>/<program name>.c. Functions are written in
// address order, each preceded by a comment with its entry address.
//@category VNTools

import java.io.File;
import java.io.PrintWriter;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.listing.Function;

public class DumpDecompiled extends GhidraScript {
	@Override
	protected void run() throws Exception {
		String[] args = getScriptArgs();
		File dir = new File(args.length > 0 ? args[0] : ".");
		dir.mkdirs();
		File out = new File(dir, currentProgram.getName() + ".c");
		DecompInterface decomp = new DecompInterface();
		decomp.openProgram(currentProgram);
		int count = 0;
		try (PrintWriter w = new PrintWriter(out, "UTF-8")) {
			for (Function f : currentProgram.getFunctionManager().getFunctions(true)) {
				if (monitor.isCancelled()) {
					break;
				}
				w.println("// ==== " + f.getName() + " @ " + f.getEntryPoint());
				DecompileResults r = decomp.decompileFunction(f, 60, monitor);
				if (r.decompileCompleted()) {
					w.println(r.getDecompiledFunction().getC());
				} else {
					w.println("// decompilation failed: " + r.getErrorMessage());
				}
				count++;
			}
		}
		decomp.dispose();
		println("Wrote " + count + " functions to " + out);
	}
}
