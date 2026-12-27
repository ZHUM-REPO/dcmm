// The page somebody sees who opens the server's address: what this is, and
// what it keeps.

export const about = () => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>DCMM's server</title>
<style>
:root { color-scheme: light dark; }
body { max-width: 42rem; margin: 3rem auto; padding: 0 1.2rem; font: 16px/1.6 system-ui, sans-serif; }
h1 { font-size: 1.5rem; } h2 { font-size: 1.1rem; margin-top: 2rem; }
</style>
</head>
<body>
<h1>DCMM's server</h1>
<p>It belongs to <a href="https://github.com/ZHUM-REPO/dcmm">Deadlock Custom Mod Manager</a>, an unofficial mod manager for Deadlock, and keeps three lists that people fill together. DCMM works without it.</p>
<h2>What it keeps</h2>
<ul>
<li><strong>Reports of broken mods:</strong> the numbers of the mod and its file on GameBanana, what is wrong (for example "crashes the game"), the game's version, the day. They go after 120 days.</li>
<li><strong>Which mod a file belongs to:</strong> a checksum of the file, the numbers of the mod and its file on GameBanana, how many had it, and the day.</li>
<li><strong>Shared crosshairs:</strong> size, gap, color and the other values, the day, and the number of likes.</li>
</ul>
<p>With a report, a crosshair and a like there is also a scrambled number, so that nobody counts twice. DCMM makes another one for each thing you vote on; it does not say who you are, and two of them cannot be connected.</p>
<h2>What it does not keep</h2>
<p>No names, no accounts, no Steam IDs, no e-mail addresses, no text anybody typed, and no internet addresses. Cloudflare, which runs the computers this is on, sees internet addresses as every web host does, and counts requests for a minute to stop floods.</p>
<h2>You decide</h2>
<p>DCMM sends something only after you switched it on or pressed the button for it. In DCMM you can take back a report, a like and a crosshair at any time; then it is deleted here.</p>
</body>
</html>
`;
