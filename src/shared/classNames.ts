/** A class attribute from the parts that apply (false, null and undefined left out). */
export function classNames(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}
