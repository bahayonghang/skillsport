# SkillPort 2.4：更新中心玻璃材质、阶段化尺寸与信息密度优化规格

> 状态：已确认并发布到 GitHub；2026-12-21 按 Codex 评审核验结果修订；玻璃参数由 UC-06 真机选定
> GitHub 父 Spec Issue：[bahayonghang/skillsport#150](https://github.com/bahayonghang/skillsport/issues/150)
> 配套文档：[`tickets.md`](tickets.md)（7 张 Tracer-Bullet 工单）· [`DESIGN.md`](../../../DESIGN.md)（原生玻璃设计契约）· [`../2.3-update-center-layout/spec.md`](../2.3-update-center-layout/spec.md)（2.3 已落地的更新中心工作台）
> 依据：三张深色 Mica 实机截图（检查表单、检查进度、库存审阅）加源码核对。文中的合成数值按设计 token 计算，不是真机取色结果。

## Problem Statement

2.3 解决了更新中心的宽度、固定底栏和行信息问题，但用户在真机上仍然觉得它「和整体不搭、没有毛玻璃效果、存在大量空白」。核对后分成四组问题。

**1. 看不到玻璃，只看到重影**

- 主窗口的侧栏和页面直接坐在 Mica 上，会带上壁纸的色调；更新中心弹窗是一块中性灰板。原因是 Mica 要先后穿过遮罩、弹窗阴影和弹窗填充三层，最后只剩深色约 2.2%、浅色约 3.2%。其中阴影是容易漏掉的一层：引擎把投影画满整个弹窗矩形，弹窗内部也被压暗，不只是边缘。
- 弹窗填充又不是完全不透明，背后的技能名和侧栏文字没有经过模糊就透上来，形成清晰的重影。按 token 计算，重影与弹窗底色的亮度比约为 1.06 比 1，截图里肉眼可读。
- 引擎没有元素级背景模糊，所以「半透明填充」在应用内部只会产生重影，不会产生毛玻璃。当前做法付出了重影的代价，却没有得到玻璃的观感。

**2. 短内容占用整块工作台**

- 2.3 规定所有阶段共用同一个 1024 x 760 的固定框架，短内容顶端对齐。结果是检查表单下方约 372 px 空白，检查进度下方约 416 px 空白，都超过中间区域的一半。
- 同一规则还影响没有截图的状态：只有一项更新的确认、全部分桶为空的库存、更新完成后的结果摘要，都会在 760 px 高的弹窗里只显示一两行内容。

**3. 检查进度没有进度**

- 检查期间一直显示「Checked 0 / 6」，进度条停在 0%。原因在核心层：仓库的完成与失败事件要等第一轮下载全部结束后才一起发出。截图本身就是证据：下载并发上限是 4，而 6 个仓库都已列为「正在检查」，说明至少有 2 个早已下载结束，计数却仍是 0。
- 界面只列出仓库名，没有逐仓库状态；仓库一旦完成就从列表消失，失败也不会留下痕迹。
- 这个阶段没有底部操作区，也没有说明关闭弹窗后检查会怎样。实际行为是检查继续运行，但结束或失败时没有任何提示。

**4. 库存行和计数难以读懂**

- Hash 标签在每一行都显示 `sha256- → sha256-`。真实摘要带有算法前缀，短哈希取的前 7 个字符正好是前缀本身。测试夹具用的是不带前缀的十六进制串，所以没有发现。
- 每行四个带边框的标签与技能名争夺注意力，URL 又重复了仓库信息。
- 底栏显示「9 selected」和「Apply selected (9)」，同屏却只有 4 行更新，旁边还有「Force update (4)」。9 是 4 项更新加 5 项新增，数字正确，但界面没有说明。
- 8 个分桶中计数为 0 的分桶和有内容的分桶一样显眼。

## Solution

继续使用 2.0 以来的原生玻璃基线：只用系统材质，不引入元素级模糊，不修改 GPUI，保留四链不透明降级和 WCAG 2.2 AA 门禁。

- **弹窗直接坐在 Mica 上**：更新中心打开时，标题栏以下的工作区内容退场，不再绘制；遮罩和弹窗填充同时变薄，阴影不再压暗弹窗内部。系统对壁纸做的模糊因此能透过弹窗显示出来，重影随内容一起消失。不透明链今天就是这个效果：它的遮罩本来就完全盖住工作区。具体透明度由真机原型决定。
- **两档高度**：保留 1024 px 宽度，高度分为紧凑（480 px）和工作台（760 px）两档。检查表单、执行进度、短库存、单项确认和结果摘要使用紧凑档；只有列表确实较长时才使用工作台档。切换分桶时尺寸仍然不变。
- **真实的检查进度**：仓库检查完一个就报告一个。进度阶段改为逐仓库的状态行，显示检查中、已完成或失败，并保留底部操作区，说明可以在后台继续；后台结束或失败时给出提示。
- **更安静、更准确的库存**：短哈希去掉算法前缀；行内元信息改成一行弱化文字，去掉重复的 URL 和逐个边框；底栏说明已选数量由哪些分桶组成；计数为 0 的分桶退为弱化数字。

## User Stories

1. As a user on Windows 11 with Mica enabled, I want the Update Center dialog to pick up my desktop's material tint, so that it looks like part of the same app as the sidebar and pages.
2. As a user, I want no workspace text to be readable through the dialog, so that skill names behind it never collide with the text I am reading.
3. As a user in light mode, I want the same glass treatment and legibility as in dark mode, so that switching themes does not change how trustworthy the dialog looks.
4. As a user who turned off transparency, uses High Contrast, chose the solid material, or runs an unsupported Windows build, I want the dialog to stay fully opaque, so that nothing about my accessibility choice changes.
5. As a user, I want the title bar, window buttons, and toasts to stay visible and usable while Update Center is open, so that I can still move, minimize, or close the window.
6. As a user closing Update Center, I want my previous page to return at the same scroll position, selection, and keyboard focus, so that the workspace stepping back never loses my place.
7. As a user confirming a small destructive action elsewhere in the app, I want the existing dialogs to keep showing the workspace behind them, so that I can still see what I am about to delete.
8. As a user choosing a check mode, I want the dialog to be about as tall as the form, so that I am not looking at a mostly empty panel.
9. As a user watching a check or an update run, I want the dialog to fit the progress content, so that the status is the main thing on screen.
10. As a user confirming one or a few updates, I want a compact confirmation, so that a single row does not sit in a full workbench.
11. As a user whose inventory is empty or short, I want a compact inventory with a clear empty message, so that "nothing to do" reads as a result and not as a loading failure.
12. As a user with a long bucket, I want the 1024 x 760 workbench with at least as many visible rows as 2.3 guarantees, so that reviewing a large inventory does not get worse.
13. As a user switching between buckets, I want the dialog size and position to stay fixed, so that the controls I am about to click never jump.
14. As a user changing the scope or mode in the toolbar, I want the dialog to keep its size until the new data arrives, so that a fast local read never makes it flicker.
15. As a user on the 760x480 minimum window, I want both heights to clamp to the same available height with header and footer reachable, so that small windows keep working.
16. As a user looking at a short bucket inside the workbench, I want the list to have a visible surface of its own, so that the remaining space reads as the list area and not as missing content.
17. As a user running a check, I want the completed count and bar to advance as each repository finishes, so that I can tell the check is working.
18. As a user running a check, I want one row per repository with its current status, so that I can see which repository is slow or failed.
19. As a user checking many repositories, I want the repositories still being checked and the failed ones at the top, so that the interesting rows are visible without scrolling.
20. As a user running a check, I want to be told that I can close the dialog and the check will continue, so that I do not have to wait in front of it.
21. As a user who closed the dialog during a check, I want a message when the check finishes or fails, so that I know when to come back.
22. As a user reviewing an update, I want the short hashes to show the part that differs between local and remote, so that I can see that the content really changed.
23. As a user, I want the full digest, including its algorithm, in the tooltip, so that I can still compare exact values.
24. As a user scanning inventory rows, I want the skill name to stand out and the repository, path, and hash to read as one quiet line, so that I can scan a long list quickly.
25. As a user, I want the source URL to appear in the row only when the repository is unknown, and to stay available in the repository tooltip and the source details, so that rows do not repeat the same information.
26. As a user about to apply, I want the footer to say which kinds of decisions make up the total, so that "9 selected" is never a surprise when I see 4 rows.
27. As a user scanning bucket tabs, I want empty buckets to recede while failures keep their danger tone, so that the buckets with work stand out.
28. As a screen reader user, I want bucket counts, repository status, and row metadata to keep complete accessible names, so that the quieter visuals lose no information.
29. As a user with English or Chinese UI at 80% to 150% font scale, I want every phase to avoid overlap and clipping, so that the compact height is usable for large text.
30. As a user who disabled animations, I want the workspace and dialog size to change instantly, so that no whole-surface fade is introduced.

## Implementation Decisions

### 1. Workspace step-back and dialog material (`ui` overlay, `theme`, and shell boundaries)

- Add an **opt-in** step-back mode to centered dialogs. While at least one open dialog asks for it and the window is in a Mica chain, the shell does not paint anything below the title bar except the overlay layer. Update Center is the only dialog that opts in for 2.4.
- Modals stacked below an open step-back dialog are not painted either, for example the skill detail drawer that opened Update Center. Otherwise the drawer's text and its own scrim would stay under the dialog. They stay mounted, and painting and focus return to them when the step-back dialog closes.
- The workspace is hidden from painting, not removed. Its layout, scroll offsets, selection, and running work stay alive, and closing the dialog restores focus through the existing path.
- The change is an immediate switch in both directions. The rule against animating whole-surface opacity stays in force.
- Opaque chains need no step-back: their scrim is already pre-composited to full opacity and covers the workspace. High Contrast, solid material, reduced transparency, and unsupported builds therefore render exactly as today.
- The step-back mode has its own scrim and dialog fill tokens. The shared scrim, dialog surface, and flyout tokens keep their values, so the other dialogs, menus, tooltips, toasts, and charts do not change.
- The modal shadow must not darken the inside of a step-back dialog. Either it is painted only outside the dialog bounds, or it is dropped in this mode.
- **Material contract** for candidates A and B, testable on the token composites (candidate C keeps only the contrast term):
  - *Backdrop share*: the fraction of the window backdrop that survives scrim, any shadow painted underneath, and the dialog fill. It must be between 0.15 and 0.40 in Mica chains.
  - *Ghost text*: none. Neither workspace content nor a modal below the dialog is painted while a step-back dialog is open.
  - *Contrast*: primary, muted, danger, and accent text on the dialog and on its list surface reach at least 4.5:1 on both Mica reference colors and in both opaque chains.
- Starting candidates for the real-device prototype, computed from current tokens on the Mica reference colors (dark `#202020`, light `#F3F3F3`):

  | Candidate | Scrim alpha | Dialog fill alpha | Shadow under the fill | Backdrop share (dark / light) | Muted text contrast (dark / light) |
  | --- | --- | --- | --- | --- | --- |
  | Today | 0.45 / 0.32 | 0.92 / 0.94 | 0.50 / 0.22 | 0.022 / 0.032 | 6.7 / 6.4 |
  | A | 0.20 | 0.72 | none | 0.224 | 7.0 / 5.9 |
  | B | 0.12 | 0.60 | none | 0.352 | 7.1 / 6.0 |
  | C (fallback) | as today | 1.00 | hidden by the fill | 0 | not a glass option |

- Decision rule: the maintainer compares A, B, and C on a real device, using the two heights from decision 2. Only samples that ran in the Mica chain with a foreground backdrop readback of 2 count for A and B. Tuned values are checked against the whole material contract before they are recorded: for example, scrim 0.40 with fill 0.60 keeps muted text at 4.6:1 in light mode but drops danger text to 4.3:1. If A or B is accepted, its values become the tokens. If neither is accepted because the workspace disappears around the dialog, use C: an opaque dialog with the workspace still visible around it, which removes the ghosting but is not glass. With C the fill of Update Center is alpha 1.00 in both Mica themes, the workspace stays painted, and the shared tokens keep their values. The chosen candidate is recorded in this section before the material ticket starts.
- **Chosen (2026-12-22, UC-06 #151): candidate B.** The maintainer compared A, B, and C on a real device and picked B.
  - Final values for both Mica themes: scrim alpha 0.12, dialog fill alpha 0.60, no shadow inside the dialog, page body below the title bar hidden. The backdrop share is 0.352, inside the 0.15 to 0.40 range.
  - Reason: B lets about twice as much wallpaper tint into the dialog as A in dark mode (channel spread 6 to 8 against 3 to 5 on a saturated wallpaper), every contrast check passes, and no page text shows through. C keeps the page visible but has no glass at all.
  - Accepted limits: the tint is subtle, most of all in light mode, because Mica only samples a blurred wallpaper color. The area around the 480 px form becomes plain Mica.
  - Contrast, lowest of body, muted, danger, and accent text on the dialog and list surfaces: 5.74:1 in dark Mica, 5.53:1 in light Mica, 6.37:1 in dark opaque, 6.31:1 in light opaque.
  - Samples: OS build 26300.10253, 125% DPI, 1920x1080 physical client area, light and dark on one neutral and one saturated wallpaper, plus inactive windows. `DWMWA_SYSTEMBACKDROP_TYPE` read back 2 for every sample.

### 2. Two dialog heights derived from the current phase (Update Center and dialog boundaries)

- This **replaces** the 2.3 rule that one fixed frame serves every phase. The rest of the 2.3 frame anatomy stays: fixed top strips, one flexible region, a 64 px action region, and a non-scrolling dialog body.
- Width stays 1024 px in both frames, so the left and right edges never move. Height is `min(480 px, available)` for **compact** and `min(760 px, available)` for **workbench**, using the existing viewport clamp:

  | Viewport | Compact | Workbench |
  | --- | --- | --- |
  | 760x480 | 728x408 | 728x408 |
  | 1024x640 | 992x480 | 992x568 |
  | 1920x1080 | 1024x480 | 1024x760 |

- The frame is a pure function next to the existing footer-kind derivation. Its inputs are the runtime state, the kind of the pending command, and the last resolved frame. The existing footer state is not enough: changing scope or mode clears the review before loading, so a first load and a reload look the same.

  | State | Frame |
  | --- | --- |
  | Check form | Compact |
  | Refresh, retry, and any running write job | Compact |
  | Loading or preparing a preview | Keeps the current frame; the first load starts compact |
  | Inventory, confirmation, and reset preview | Workbench when the longest list has more than 3 rows, otherwise compact |
  | Terminal result summary, or load failure with Retry and no inventory on screen | Compact |
  | Check failure that keeps an earlier inventory on screen | Frame of that inventory |
  | Approval, force, mirror, cleanup, clear, and source-details panes | Keeps the frame of the inventory they were opened from |
  | Expanded failure details | Keeps the current frame and scrolls inside it |

- For an inventory, the longest list is the largest **visible** bucket of the loaded review, not the selected one. A regular inventory shows 8 buckets, a repository-sync review shows 4. The same visible set decides whether every bucket is empty. The result is fixed until another review loads, so switching buckets, toggling selections, and opening panes never resize the dialog.
- The dialog stays vertically centered. Size changes are immediate and happen only when a phase starts or its data arrives.
- The dialog primitive gains a way for a hosted view to change its height while open, following the existing pattern for the close lock. Dialogs that do not use it behave as before.
- The inventory list region gets one card surface with a hairline border and the `well` radius. Rows inside it keep only their divider. This separates the list area from unused dialog space when a short bucket is shown in the workbench frame. The 2.3 visible-row minimums (1, 3, and 6 rows) still hold.
- The hairline is composited on the dialog surface, because in the dark opaque chain the card and the dialog share one color and the plain border token is almost invisible on it. Metadata tags that are still in use when the list surface lands lose their fill and keep only their outline: muted text on a tag fill over the card reaches only about 4.0 to 4.5:1 in dark Mica.
- An empty bucket uses the shared empty-state component, centered in the list region, with the bucket's existing text.
- When every visible bucket is empty, the message says that everything is up to date only if the inventory on screen comes from a check that succeeded. Otherwise it says that there are no recorded results and points to the check. An empty inventory alone proves nothing: it looks the same after Clear, before the first check, and after a clean check, and core fills in the current time when no entries exist.
- When the failed bucket has rows and the others are empty, the empty buckets never claim that everything is up to date, and the failed bucket still shows its rows with Retry.

### 3. Check progress (core snapshot acquisition, Central model, and Update Center boundaries)

- Core reports a repository as completed or failed **when that repository settles**, not after all downloads finish. A failure that will be retried is not final: the repository stays in the checking state until the retry settles. Event names, payload fields, final inventory contents, concurrency, and retry policy do not change.
- Progress events follow the order in which repositories settle. The list of final failures and the retry queue keep today's acquisition order, because fail-fast callers return the first failure and retries run one by one in that order after the first pass.
- The desktop progress model keeps one entry per repository seen in the run, with its name and a status of checking, completed, or failed. Entries are no longer dropped when a repository settles. Repositories served from the cache may settle without a start event and still get an entry. Events of another operation and events after finalizing are still ignored.
- The progress phase shows the scope, a count line with failures when there are any, the progress bar, and a list of 40 px status rows. Checking rows come first, then failed, then completed. Inside a group, rows follow the order in which each repository first appeared, not its key. Repositories that have not started appear only in the count, because core does not send their names in advance.
- Status is conveyed by icon and text, never by color alone.
- The phase keeps the pinned action region. It holds a short note that the check continues after closing, and one secondary button that closes the dialog. There is no Cancel, because the core refresh path has no cancellation signal; adding one is out of scope.
- When a check finishes or fails and Update Center is no longer open, the app shows one toast. The shell owns it, because the dialog and its subscription are gone by then, and the finished event of the desktop model (not a core event) says which command ran:

  | Finished command | Update Center closed | Update Center open |
  | --- | --- | --- |
  | Refresh or retry, no failed repository | One success toast | No toast for a refresh; a retry keeps its existing success toast |
  | Refresh or retry, some repositories failed | One toast with the failed count | No toast for a refresh; a retry keeps its existing partial toast |
  | Refresh or retry, the command or its inventory returned an error | One error toast | The existing error toast |
  | Plain load or preview | No toast | As today |
  | The target changed before the check ended | No toast | No toast |

- After a check that ended in the background with an inventory, the next plain opening of Update Center on the same target uses the scope and mode of that check, once. Inventories are stored per scope and mode, so the default opening could otherwise show a different one. A failed check changes nothing. The entry button stays disabled while a check runs, as today.
- Write jobs keep their current progress content, Cancel button, and close lock.

### 4. Inventory row metadata (Central updates view-model boundary)

- A short hash is the first 7 characters **after** the algorithm prefix, where the prefix is everything up to and including the last colon. Values without a colon behave as today. The tooltip keeps the full original value of both sides.
- If the two short values are equal while the full values differ, the row still shows both; no extra logic is added to pick differing characters.
- Line 2 becomes a single quiet line without boxes: values only, muted text, separated by spacing. Order is repository, path, hash. Paths and hashes keep the code type role. Each segment keeps its tooltip, and its accessible name includes the field label.
- The URL appears in the row only when the repository is unknown or unresolved: it is flagged as unknown, its id is missing or blank, the id matches no repository, or its name is blank. The built-in unknown repository has a real id and name, so the flag must be checked.
- When the row hides a URL, the repository segment carries the full original value in its tooltip and accessible name. The update confirmation has no "Source details" action, so this is the only place to read it there. The source-details pane keeps the URL and shows the original value when it is not a GitHub repository address.
- Row height (72 px), truncation order, the unavailable-preview notice, bucket coverage, and the "Source details" action keep their 2.3 behavior.

### 5. Counts and selection summary (Update Center footer and shared count tabs)

- The footer note next to the primary button lists the non-zero parts of the current decisions, for example "4 updates, 5 additions". The parts use the same counting as the decision total, so they always add up to the number on the primary button: updates, imported additions, skipped additions, additions shown again, kept skills, deleted skills, and cleanup paths. Additions and missing skills count by default, so clearing the updates alone does not reach zero.
- When nothing is selected the note says so. When the note does not fit it truncates on one line with the full text in a tooltip; it never pushes the primary button out of the footer.
- Zero-count tabs show a muted plain numeral without a pill, matching the existing Facet badge rule. This also applies to a selected tab: its selection is shown by the tab background, border, and label. Every bucket of the current review stays present (8 for a regular inventory, 4 for repository sync), in the same order, with the same keyboard behavior and accessible names. Tabs with a count keep their tones, including the danger tone of failed repositories.
- The approval pane keeps its full per-bucket summary.

## Testing Decisions

Tests assert what a user can observe: rendered geometry, visible text, event order, focus, and state after an action. They do not assert widget trees. Existing seams cover the work, and no new seam is needed.

- **Mounted shell seam** (prior art: the shell and Central page harnesses), because the `ui_overlay` harness has no real shell:
  - With step-back in a Mica chain, elements inside the workspace are not painted while the dialog is open and are painted again after closing by button, `Esc`, or backdrop, with focus restored. Title bar and toasts stay painted. Assertions probe children of the hidden container, because the engine still records the bounds of the container itself.
  - Opening the update confirmation from the skill detail drawer also stops painting the drawer; closing the confirmation brings the drawer and its focus back.
  - In opaque chains, and for dialogs that do not opt in, workspace painting is unchanged. With a second dialog stacked on top, the workspace returns only after the opted-in dialog closes.
- **Dialog primitive seam** (prior art: `ui_overlay`):
  - Closing, the commit lock, and focus restoration keep working for a step-back dialog.
  - A hosted view can change the dialog height while open; the dialog stays centered, inside the viewport, and focus-trapped.
- **Mounted Update Center seam** (prior art: `central_updates`, `platform_page`):
  - Frame sizes per phase match the table in decision 2 at 760x480, 1024x640, and 1920x1080.
  - Bucket switching, selection changes, and opening and leaving a pane keep the dialog bounds identical, both in a compact and in a workbench inventory.
  - Boundary fixtures with a longest list of 3 and 4 rows select compact and workbench.
  - Changing scope or mode keeps the bounds until the load settles: a long inventory that becomes short, a short one that becomes long, and a load that fails and then shows Retry in the compact frame.
  - At 1024x640 and larger, the check form, a progress list of 6 repositories, and a 3-row inventory do not scroll in the compact frame at 100% font scale in either language. At 760x480 only 290 px remain between header and footer, so the content may scroll inside the dialog; the row minimum, reaching the last item, and the visible footer are asserted instead.
  - The 2.3 visible-row minimums, action-region pinning, and single-line tab assertions still pass. Fixtures that expected 1024x760 for short content are updated to the new table.
  - The footer summary parts add up to the primary button count for a mixed selection, and change when an item is toggled.
  - A repository-sync review keeps its 4 buckets in every case above.
  - Toast counts match the table in decision 3, and the opening after a background check shows its inventory.
- **Pure logic unit tests** (prior art: Update Center view tests and the Central progress model tests):
  - Frame derivation for every state in the table.
  - Short hash for `sha256-manifest:`, `sha256-v1:`, `fnv1a64:`, and unprefixed values, with full values in the tooltip.
  - URL fallback for known, flagged unknown, missing, dangling, and unnamed repositories.
  - Progress entries for start, completion, failure, cached completion without start, first-appearance order, foreign operation ids, and events after finalizing.
- **Core snapshot acquisition seam** (prior art: tests that inject an acquirer):
  - With one repository finished and another still blocked, the completed event of the first has already been observed.
  - A retryable failure emits no failed event before its retry settles, and each repository settles exactly once.
  - With repositories finishing in reverse order, the returned failures and the retry order still follow the acquisition order.
- **Static design seams** (prior art: `design_drift`, `contrast`, `style_guard`, theme token tests):
  - The backdrop share stays within its range and includes any shadow painted under the dialog.
  - The four-chain contrast suite covers the step-back dialog, its list surface, status rows, and zero-count tabs.
  - New size tokens (compact height, progress row height) are registered in the `DESIGN.md` size mapping and compared with Rust.
- **Native visual verification** (prior art: the 2.3 real-device record): Windows 11 at 125% DPI, Light/Dark x Mica/Opaque, at least two wallpapers (one neutral, one saturated), the three window sizes used in 2.3 (physical pixels, recorded together with the logical size), English/Chinese, and 80%/150% font scale. Record the OS build and the backdrop readback for every sample. Token arithmetic never replaces this step.

## Out of Scope

- Element-level blur, a forked or patched GPUI, blurring a captured snapshot of the workspace, or a synthesized wallpaper tint. The engine has no element backdrop blur, and its window capture API is only compiled for tests.
- Acrylic, HyperGlass, or a separate operating system window for Update Center.
- Moving Update Center out of a dialog into a page.
- Changing the material of other dialogs, sheets, menus, or tooltips. They share the interior shadow behavior described above; whether they should follow is a separate decision after 2.4 ships.
- Cancelling a running check.
- Remembering a dialog size, or letting the user resize it.
- Showing repositories that have not started yet by name.
- Changing inventory data shapes, the database schema, decision semantics, or default selections.
- The user's own font choice, which explains the serif text in the screenshots.

## Further Notes

- The workspace disappearing around the dialog is the real cost of candidates A and B. On a 1920x1080 window the area around the dialog becomes plain Mica. It departs from the 2.2 rule that workspace context stays visible behind centered dialogs, so the material ticket must record this exception in `DESIGN.md` for step-back dialogs only.
- Mica samples the desktop wallpaper, not the app. The result is "the dialog is made of the same material as the window", not "the page behind the dialog is blurred". If the maintainer expects the second effect, none of the candidates provide it.
- When a short bucket is opened next to a long one, for example 4 updates beside 58 leftovers, the workbench frame still leaves about 250 px below the rows. This is the price of a stable size while switching buckets. The list surface from decision 2 gives that space a purpose but does not remove it.
- An inactive window shows a flat Mica color. The dialog must still look intentional in that state.
- Keep every production Rust file under the 800-line cap, route new copy through both locale files, and avoid U+2014 em dashes in UI copy and in these docs.
