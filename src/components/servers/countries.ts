// Names of countries by their two letters.

const names = new Intl.DisplayNames(["en"], { type: "region", fallback: "code" });

export function countryName(code: string): string {
  try {
    return names.of(code) ?? code;
  } catch {
    // quiet: two letters that are no country.
    return code;
  }
}
