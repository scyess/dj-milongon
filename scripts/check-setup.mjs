// `npm run check-setup`: checks this machine can run DJ Milongón from source
// (see setup-checks.mjs). Its own file, so it always runs: there's no "am I
// the script being run?" test to get wrong (e.g. through a symlink).
import { main } from "./setup-checks.mjs";

main();
