// Is what GameBanana says about many mods at once (_bIsNsfw) the same as what the store's list marks?
const marks = new Map();
for (const page of [1, 2, 3, 4]) {
  const list = await (await fetch(`https://gamebanana.com/apiv11/Mod/Index?_nPerpage=50&_aFilters%5BGeneric_Game%5D=20948&_nPage=${page}&_csvProperties=_idRow,_bHasContentRatings`)).json();
  for (const r of list._aRecords ?? []) marks.set(r._idRow, r._bHasContentRatings === true); await new Promise((r) => setTimeout(r, 900));
}
const ids = [...marks.keys()]; let same = 0; const other = []; let refused = 0;
for (let i = 0; i < ids.length; i += 50) {
  const r = await fetch(`https://gamebanana.com/apiv11/Mod/Multi?_csvRowIds=${ids.slice(i, i + 50)}&_csvProperties=_idRow,_bIsNsfw`); if (r.status !== 200) { refused++; continue; }
  for (const x of await r.json()) if (x._bIsNsfw === marks.get(x._idRow)) same++; else other.push(`${x._idRow} list ${marks.get(x._idRow)} many ${x._bIsNsfw}`); await new Promise((r) => setTimeout(r, 900));
}
console.log(`${ids.length} mods, ${[...marks.values()].filter(Boolean).length} marked in the list; the same: ${same}, different: ${other.length} ${other.slice(0, 12).join("; ")}; refused: ${refused}`);
process.exit(0);
