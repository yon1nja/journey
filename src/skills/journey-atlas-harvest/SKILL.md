---
name: journey-atlas-harvest
description: Harvest the atlas - collect universal knowledge (infrastructure, tool gotchas, working preferences, playbooks) from many journeys into the Journey atlas, proposing every change in the chat and applying only what the user approves. Examples - "harvest the atlas", "collect knowledge from my journeys into the atlas", "update the atlas from recent journeys".
---

# Harvest the atlas

1. Run `journey guide` and read its atlas section. It is the authoritative guide for the installed version.
2. **Where:** work from `~/.journey` (or `$JOURNEY_HOME`), not from inside a journey, so no single journey's instructions or imports shape a job that spans all of them. If you were started inside a journey, say so and continue, without importing anything into it.
3. **Know the atlas:** `journey atlas` and `journey atlas list --json`. Reuse existing regions, and update existing entries instead of duplicating them. Read an entry before proposing a change to it.
4. **Find pending journeys:** `journey atlas scan --json` lists journeys of every status that changed since their last scan, or were never scanned, newest first. If there are many, take a batch of about 10 from the top, say how many remain, and record only the batch.
5. **Read each pending journey:** its `README.md`, `AGENTS.md` and `docs/**`, and its Claude Code memory if it exists: `~/.claude/projects/<journey path with every / and . replaced by ->/memory/*.md` (for example `/Users/me/.journey/journeys/foo` → `-Users-me--journey-journeys-foo`). Also read the memory of journeys the scan didn't list when their memory files are newer than that journey's latest `scanned_at` in `atlas-scan.jsonl`, and count those journeys as read.
6. **Pick out universal knowledge:** facts, gotchas, preferences and procedures that hold beyond that one journey. Leave out the journey's own status, decisions about its own scope, and task notes.
7. **Propose in the chat, never in a file.** Write no proposal document. In one message:
   - First, the atlas outline as it would look after the changes: regions and entries, with new and updated entries marked.
   - Then one numbered item per change: the target `region/entry` and whether it's **new** or an **update** (for an update, the lines that change); the content, or a close summary; the source journeys and files; one line on why it's universal; and its **consumers**: journeys that should import it, and local copies to replace once it lives in the atlas (a doc passage, or a Claude memory file).
   - Then ask which items to apply (all, some by number, or none), and whether to adjust any. Wait for the answer.
8. **Apply only the approved items,** in this order:
   1. Write the entry: `journey atlas new <region>/<entry>`, then fill in the printed file, with a frontmatter `description:`. For an update, edit the existing file.
   2. Migrate its consumers: `journey atlas use <region>/<entry> --journey <id>` for each approved consumer. In a journey doc, replace the duplicated passage with a one-line pointer to the atlas entry. For a Claude memory, delete the memory file and its line in that project's `MEMORY.md`. Touch nothing the user didn't approve.
9. **Record the scan, after applying:** `journey atlas scan record <every journey read this run> --note "<n> proposed, <m> applied"`. Include journeys with no findings and journeys whose proposals were rejected, so the next run skips them until they change. Record last, because applying edits consumer journeys and would mark them changed again.
10. **Report** in a few lines: what was written, what was migrated, what was skipped, and how many journeys remain pending.
