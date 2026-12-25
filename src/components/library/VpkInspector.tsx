// Looks into a VPK that is not in the library.

import { Search } from "lucide-react";
import { useState } from "react";
import { Badge, Modal } from "../ui";
import { formatBytes, kindLabel, plural } from "../../lib/format";
import type { VpkReport } from "../../lib/types";

export function VpkInspector({ report, onClose }: { report: VpkReport; onClose: () => void }) {
  const [filter, setFilter] = useState("");
  const needle = filter.trim().toLowerCase();
  const shown = needle ? report.files.filter(([p]) => p.includes(needle)) : report.files;
  return (
    <Modal size="lg" title={`VPK inspector · ${report.fileName}`} onClose={onClose}>
      <div className="row wrap">
        <Badge tone="accent">{kindLabel(report.kind)}</Badge>
        {report.hero && <Badge>{report.hero}</Badge>}
        <Badge>VPK v{report.version}</Badge>
        <Badge>{plural(report.entries, "file")}</Badge>
        <Badge>{formatBytes(report.totalSize)} unpacked</Badge>
        {report.chunked && <Badge tone="warning">needs chunk files</Badge>}
      </div>
      <h3>Folders</h3>
      <div className="row wrap">
        {report.folders.map(([folder, count]) => (
          <Badge key={folder}>
            {folder} · {count}
          </Badge>
        ))}
      </div>
      <h3>Files</h3>
      <div className="search-box">
        <Search size={14} aria-hidden />
        <input className="input" placeholder="Filter paths…" value={filter} onChange={(e) => setFilter(e.target.value)} />
      </div>
      <div className="file-tree">
        <ul>
          {shown.slice(0, 1500).map(([path, size]) => (
            <li key={path}>
              <span className="truncate">{path}</span>
              <span className="faint">{formatBytes(size)}</span>
            </li>
          ))}
        </ul>
        {shown.length > 1500 && <div className="faint small">…and {shown.length - 1500} more.</div>}
      </div>
    </Modal>
  );
}
