// Prints one field of the tool call Claude Code sends a hook on stdin
// (`tool_input.<field>`), or nothing. Node instead of `jq`: one tool fewer
// to install, since the project needs Node anyway.
let text = "";
process.stdin.on("data", (chunk) => (text += chunk));
process.stdin.on("end", () => {
  try {
    const value = JSON.parse(text).tool_input[process.argv[2]];
    if (typeof value === "string") process.stdout.write(value);
  } catch {
    // Not a tool call we understand: nothing to print.
  }
});
