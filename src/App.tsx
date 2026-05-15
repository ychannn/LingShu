import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";

type WorkspaceSummary = {
  id: number;
  path: string;
  name: string;
  file_count: number;
  last_scanned_at: number;
};

type FileRecord = {
  id: number;
  workspace_id: number;
  path: string;
  relative_path: string;
  original_name: string;
  extension: string;
  size: number;
  modified_at: number;
  first_seen_at: number;
  status: string;
  excerpt?: string | null;
  summary?: string | null;
  category?: string | null;
  suggested_name?: string | null;
};

type WatchStatus = {
  workspace_id: number;
  path: string;
  active: boolean;
};

function App() {
  const [workspace, setWorkspace] = useState<WorkspaceSummary | null>(null);
  const [watchStatus, setWatchStatus] = useState<WatchStatus | null>(null);
  const [files, setFiles] = useState<FileRecord[]>([]);
  const [selectedFile, setSelectedFile] = useState<FileRecord | null>(null);
  const [query, setQuery] = useState("");
  const [question, setQuestion] = useState("");
  const [answer, setAnswer] = useState("");
  const [status, setStatus] = useState("选择一个工作区开始建立灵书索引。");
  const [isBusy, setIsBusy] = useState(false);

  const visibleFiles = useMemo(() => files.slice(0, 80), [files]);

  async function chooseWorkspace() {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "选择灵书工作区",
    });

    if (typeof selected !== "string") {
      return;
    }

    await scanWorkspace(selected);
  }

  async function scanWorkspace(path: string) {
    setIsBusy(true);
    setStatus("正在扫描工作区并学习文件内容...");
    try {
      const summary = await invoke<WorkspaceSummary>("scan_workspace", { path });
      const watcher = await invoke<WatchStatus | null>("watcher_status");
      setWorkspace(summary);
      setWatchStatus(watcher);
      setStatus(
        watcher?.active
          ? `扫描完成：已索引 ${summary.file_count} 个文件，自学习监听已启动。`
          : `扫描完成：已索引 ${summary.file_count} 个文件。`,
      );
      await search("");
    } catch (error) {
      setStatus(`扫描失败：${String(error)}`);
    } finally {
      setIsBusy(false);
    }
  }

  async function search(nextQuery = query) {
    const results = await invoke<FileRecord[]>("search_files", {
      query: nextQuery,
      limit: 80,
    });
    setFiles(results);
    setSelectedFile((current) => current ?? results[0] ?? null);
  }

  async function refreshSuggestion(file: FileRecord) {
    setIsBusy(true);
    setStatus("正在刷新命名和分类建议...");
    try {
      await invoke("generate_suggestion", { fileId: file.id });
      const detail = await invoke<FileRecord | null>("get_file", { fileId: file.id });
      setSelectedFile(detail);
      await search(query);
      setStatus("建议已刷新。");
    } catch (error) {
      setStatus(`刷新失败：${String(error)}`);
    } finally {
      setIsBusy(false);
    }
  }

  async function ask() {
    if (!question.trim()) {
      return;
    }
    setIsBusy(true);
    setAnswer("");
    setStatus("正在基于本地索引回答...");
    try {
      const response = await invoke<string>("ask_question", { question });
      setAnswer(response);
      setStatus("问答完成。");
    } catch (error) {
      setStatus(`问答失败：${String(error)}`);
    } finally {
      setIsBusy(false);
    }
  }

  async function openOriginal(path: string) {
    await invoke("open_file", { path });
  }

  useEffect(() => {
    search("").catch(() => undefined);
    invoke<WatchStatus | null>("watcher_status")
      .then(setWatchStatus)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    if (!workspace) {
      return;
    }

    const timer = window.setInterval(() => {
      search(query).catch(() => undefined);
      invoke<WatchStatus | null>("watcher_status")
        .then(setWatchStatus)
        .catch(() => undefined);
    }, 5000);

    return () => window.clearInterval(timer);
  }, [workspace, query]);

  return (
    <main className="app-shell">
      <aside className="sidebar">
        <div>
          <p className="eyebrow">LingShu</p>
          <h1>灵书</h1>
          <p className="subtitle">本地优先的智能文件管理助手</p>
        </div>

        <button className="primary" disabled={isBusy} onClick={chooseWorkspace}>
          选择工作区
        </button>

        {workspace ? (
          <section className="workspace-card">
            <span>当前工作区</span>
            <strong>{workspace.name}</strong>
            <small>{workspace.path}</small>
            <small>{workspace.file_count} 个文件已索引</small>
            <small>{watchStatus?.active ? "自学习监听中" : "自学习监听未启动"}</small>
          </section>
        ) : (
          <section className="workspace-card muted">
            <span>尚未选择工作区</span>
            <small>灵书默认只读原文件，只保存索引和建议。</small>
          </section>
        )}

        <section className="qa-card">
          <h2>向灵书提问</h2>
          <textarea
            value={question}
            onChange={(event) => setQuestion(event.currentTarget.value)}
            placeholder="例如：最近的会议纪要在哪里？"
          />
          <button disabled={isBusy || !question.trim()} onClick={ask}>
            提问
          </button>
        </section>
      </aside>

      <section className="content">
        <header className="toolbar">
          <div>
            <h2>文件索引</h2>
            <p>{status}</p>
          </div>
          <form
            className="search"
            onSubmit={(event) => {
              event.preventDefault();
              search();
            }}
          >
            <input
              value={query}
              onChange={(event) => {
                const nextQuery = event.currentTarget.value;
                setQuery(nextQuery);
                search(nextQuery).catch(() => undefined);
              }}
              placeholder="搜索文件名、路径、内容片段、摘要或分类"
            />
            <button type="submit">搜索</button>
          </form>
        </header>

        <div className="main-grid">
          <section className="file-list">
            {visibleFiles.length === 0 ? (
              <div className="empty">暂无文件。请选择工作区或换一个关键词。</div>
            ) : (
              visibleFiles.map((file) => (
                <button
                  key={file.id}
                  className={`file-row ${selectedFile?.id === file.id ? "active" : ""}`}
                  onClick={() => setSelectedFile(file)}
                >
                  <strong>{file.original_name}</strong>
                  <span>{file.relative_path}</span>
                  <small>
                    {file.category ?? "未分类"} · {formatSize(file.size)}
                  </small>
                </button>
              ))
            )}
          </section>

          <section className="detail-panel">
            {selectedFile ? (
              <>
                <div className="detail-heading">
                  <div>
                    <p className="eyebrow">文件详情</p>
                    <h2>{selectedFile.original_name}</h2>
                    <span>{selectedFile.relative_path}</span>
                  </div>
                  <button onClick={() => openOriginal(selectedFile.path)}>打开原文件</button>
                </div>

                <Info label="分类建议" value={selectedFile.category ?? "暂无"} />
                <Info label="推荐命名" value={selectedFile.suggested_name ?? "暂无"} />
                <Info label="内容摘要" value={selectedFile.summary ?? "暂无"} />
                <Info label="首次发现" value={formatDate(selectedFile.first_seen_at)} />
                <Info label="最近修改" value={formatDate(selectedFile.modified_at)} />

                <div className="excerpt">
                  <h3>内容片段</h3>
                  <pre>{selectedFile.excerpt || "该文件暂不支持内容预览，只索引了元数据。"}</pre>
                </div>

                <button disabled={isBusy} onClick={() => refreshSuggestion(selectedFile)}>
                  重新学习该文件
                </button>
              </>
            ) : (
              <div className="empty">选择一个文件查看摘要、分类和命名建议。</div>
            )}
          </section>
        </div>

        {answer && (
          <section className="answer-panel">
            <h2>回答</h2>
            <pre>{answer}</pre>
          </section>
        )}
      </section>
    </main>
  );
}

function Info({ label, value }: { label: string; value: string }) {
  return (
    <div className="info-row">
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}

function formatSize(size: number) {
  if (size < 1024) {
    return `${size} B`;
  }
  if (size < 1024 * 1024) {
    return `${(size / 1024).toFixed(1)} KB`;
  }
  return `${(size / 1024 / 1024).toFixed(1)} MB`;
}

function formatDate(timestamp: number) {
  if (!timestamp) {
    return "未知";
  }
  return new Date(timestamp * 1000).toLocaleString();
}

export default App;
