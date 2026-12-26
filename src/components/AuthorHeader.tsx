import { ArrowLeft, ExternalLink, HandCoins } from "lucide-react";
import { api, copyText } from "../lib/api";
import { formatCount, formatDate, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import type { GbAuthor } from "../lib/types";
import { useApp } from "../store/app";
import { Button } from "./ui";

/** Who an author's page is about, above that author's submissions in the store. */
export function AuthorHeader({ author, found, noun, onBack }: { author: { id: number; name: string }; found: number | null; noun: string; onBack: () => void }) {
  const profile = useAsync<GbAuthor>(() => api.gbAuthor(author.id), [author.id], "author");
  const toast = useApp((s) => s.toast);
  const data = profile.data && profile.data.id === author.id ? profile.data : null;
  const picture = data?.picture ?? data?.avatar ?? null;
  return (
    <section className="author-header" aria-label={`Author: ${author.name}`}>
      {picture ? <img className="author-picture" src={picture} alt="" /> : <div className="author-picture author-picture-none" aria-hidden />}
      <div className="grow">
        <h2 className="author-name">{data?.name ?? author.name}</h2>
        <div className="muted small author-facts">
          {data?.title && <span>{data.title}</span>}
          {data && data.joined > 0 && <span>Member since {formatDate(data.joined)}</span>}
          {data && <span>{plural(data.subscribers, "GameBanana subscriber")}</span>}
          {data && data.submissions > 0 && (
            <span title="On all of GameBanana, not only for Deadlock">
              {formatCount(data.submissions)} {data.submissions === 1 ? "submission" : "submissions"}
              {data.featured > 0 ? `, ${data.featured} featured` : ""}
            </span>
          )}
          {found !== null && <span className="author-found">{plural(found, noun)} for Deadlock in this section</span>}
          {data?.banned && <span style={{ color: "var(--warning)" }}>Banned on GameBanana</span>}
          {profile.error && <span>The author's details could not be loaded: {profile.error}</span>}
        </div>
        <div className="row wrap author-actions">
          <Button size="sm" icon={<ArrowLeft size={14} aria-hidden />} onClick={onBack}>
            Back to the store
          </Button>
          <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} onClick={() => void api.openExternal(data?.profileUrl ?? `https://gamebanana.com/members/${author.id}`)}>
            View on GameBanana
          </Button>
          {(data?.support ?? []).map((way) => (
            <Button key={way.url} size="sm" variant="ghost" icon={<HandCoins size={14} aria-hidden />} title={`Opens in your browser: ${way.url}`} onClick={() => void api.openExternal(way.url)}>
              Support: {way.description}
            </Button>
          ))}
        </div>
        {data && data.contacts.length > 0 && (
          <ul className="author-contacts small" aria-label="Where to find the author">
            {data.contacts.map(({ name, value, url }) => (
              <li key={`${name}\n${value}`}>
                <span className="muted">{name}</span>{" "}
                {url ? (
                  <button type="button" className="author-link" title={`Opens in your browser: ${url}`} onClick={() => void api.openExternal(url)}>
                    {value.replace(/^https?:\/\/(www\.)?/, "")}
                  </button>
                ) : (
                  <button type="button" className="author-link" title="Copy" onClick={() => void copyText(value).then((ok) => toast(ok ? "success" : "error", ok ? `"${value}" copied` : "Could not copy to the clipboard"))}>
                    {value}
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
