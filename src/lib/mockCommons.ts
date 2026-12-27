// DCMM's own server in the browser preview. ?shared: it is there, and nobody
// was asked about it; ?shared=on: it is used; ?shareddown: it does not answer.

import type { AboutFile, HowItWorks, Said, Votes } from "./types";

const NONE: Votes = { crash: 0, looks: 0, sound: 0, nothing: 0, works: 0 };

export function commonsMock({ params, now, delay }: { params: URLSearchParams; now: () => number; delay: (ms: number) => Promise<unknown> }) {
  /** What others said: about files of the made-up library, and an update. */
  const others: Record<number, Partial<Votes>> = {
    9001: { works: 4 },
    9003: { crash: 5, looks: 1, works: 2 },
    9004: { looks: 1 },
    9902: { crash: 3 },
  };
  /** Where the server is, as DCMM's version files say. */
  let server = params.has("shared") || params.has("shareddown") ? "https://dcmm.example.workers.dev" : null;
  const said: Record<number, Said> = {};
  const questions: number[][] = [];
  const answers: { file: number; kind: HowItWorks | null }[] = [];
  const votesOf = (file: number): Votes => {
    const votes = { ...NONE, ...others[file] };
    if (said[file]) votes[said[file].kind] += 1;
    return votes;
  };
  const reach = async () => {
    await delay(60);
    if (params.has("shareddown")) throw { code: "network", message: "DCMM's server for the shared lists could not be reached. Everything else works without it." };
  };
  return {
    /** For the checks: which files were asked about, and what was said. */
    questions,
    answers,
    /** The version files say something new about the server. */
    move: (url: string | null) => {
      server = url;
    },
    /** Other people say something about a file. */
    others: (file: number, votes: Partial<Votes>) => void (others[file] = votes),
    commands: {
      commons_state: () => ({ server, said: { ...said } }),
      commons_votes: async (a: { files: number[] }) => {
        questions.push([...a.files]);
        await reach();
        return Object.fromEntries(a.files.map((f) => [f, votesOf(f)]));
      },
      commons_say: async (a: { about: AboutFile; kind: HowItWorks | null }) => {
        await reach();
        answers.push({ file: a.about.file, kind: a.kind });
        const { file, ...about } = a.about;
        if (a.kind) said[file] = { ...about, kind: a.kind, build: 27_611_886, at: now() };
        else delete said[file];
        return { votes: votesOf(file), said: { ...said } };
      },
      commons_take_back: async () => {
        await reach();
        for (const file of Object.keys(said)) {
          answers.push({ file: Number(file), kind: null });
          delete said[Number(file)];
        }
        return {};
      },
    },
  };
}
