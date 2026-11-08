import { useEffect, useMemo, useRef, useState } from 'react'
import { useI18n } from '../i18n'
import { BranchIcon, Button, CheckIcon, ChevronIcon, Notice, PlusIcon, useDismiss } from './ui'
import type { BranchInfo } from '../types'

interface Props {
  /** Repo directory whose HEAD we switch (the active workspace's effective dir). */
  gitDir: string
  /** Current branch, shown in the trigger and marked in the list. */
  currentBranch: string
  /** Called after a successful switch so the title bar re-reads git status. */
  onSwitched: () => void
}

/**
 * The name to check out for a branch row. Local branches use their name as-is;
 * a remote branch like `origin/feature` checks out its short name `feature`, so
 * git's DWIM creates a local branch tracking the remote.
 */
function checkoutName(b: BranchInfo): string {
  if (!b.isRemote) return b.name
  return b.remote && b.name.startsWith(`${b.remote}/`) ? b.name.slice(b.remote.length + 1) : b.name
}

/**
 * Title-bar branch switcher: click the branch to open a searchable list of local
 * and remote branches and check one out. Uncommitted changes are handled without ever
 * discarding work — see {@link import('../../../main/services/git.service').switchBranch}:
 * a plain checkout carries non-conflicting edits over; a conflict surfaces a
 * "Stash & switch" choice (recoverable via `git stash pop`); branches already
 * checked out in another worktree are listed but disabled.
 */
export function BranchSwitcher({ gitDir, currentBranch, onSwitched }: Props): React.JSX.Element {
  const { t } = useI18n()
  const [open, setOpen] = useState(false)
  const [branches, setBranches] = useState<BranchInfo[] | null>(null)
  const [query, setQuery] = useState('')
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  // When a switch is blocked by local changes, hold the target until the user decides.
  const [conflict, setConflict] = useState<string | null>(null)
  const [note, setNote] = useState<string | null>(null)
  const ref = useRef<HTMLDivElement>(null)
  const panelRef = useRef<HTMLDivElement>(null)

  // Close on outside click / Escape.
  useDismiss(ref, open, () => setOpen(false))

  // (Re)load the branch list each time the menu opens, resetting transient state.
  useEffect(() => {
    if (!open) return
    setQuery('')
    setError(null)
    setConflict(null)
    setNote(null)
    setBranches(null)
    window.api
      .listBranches(gitDir)
      .then(setBranches)
      .catch((err) => {
        // A rejected IPC would otherwise leave the menu on "Loading…" forever.
        setBranches([])
        setError(err instanceof Error ? err.message : String(err))
      })
  }, [open, gitDir])

  // Collapsed group keys ('local' or a remote name). A group not present is expanded.
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set())
  const toggleGroup = (key: string): void =>
    setCollapsed((prev) => {
      const next = new Set(prev)
      if (next.has(key)) next.delete(key)
      else next.add(key)
      return next
    })

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    const list = branches ?? []
    return q ? list.filter((b) => b.name.toLowerCase().includes(q)) : list
  }, [branches, query])

  // Split into the local group and one group per remote, preserving list order.
  const groups = useMemo(() => {
    const local = filtered.filter((b) => !b.isRemote)
    const remotes = new Map<string, BranchInfo[]>()
    for (const b of filtered) {
      if (!b.isRemote) continue
      const key = b.remote || 'remote'
      const arr = remotes.get(key)
      if (arr) arr.push(b)
      else remotes.set(key, [b])
    }
    return { local, remotes: [...remotes.entries()] }
  }, [filtered])

  // Offer to create the typed name as a new branch (from the current HEAD) when
  // it isn't already an existing branch (local, or the short name of a remote one).
  const newName = query.trim()
  const canCreate =
    branches !== null && newName.length > 0 && !branches.some((b) => checkoutName(b) === newName)

  const doSwitch = async (branch: string, stash: boolean): Promise<void> => {
    setBusy(branch)
    setError(null)
    setNote(null)
    try {
      const res = await window.api.switchBranch(gitDir, branch, stash ? { stash: true } : undefined)
      if (res.error) {
        if (res.dirtyConflict) {
          setConflict(branch) // offer Stash & switch
        } else {
          setError(res.error)
          setConflict(null)
        }
        return
      }
      onSwitched()
      if (res.stashed) {
        // Leave the menu open just long enough to tell the user where their work went.
        setConflict(null)
        setNote(t('branch.stashedNote'))
        void window.api.listBranches(gitDir).then(setBranches)
      } else {
        setOpen(false)
      }
    } finally {
      setBusy(null)
    }
  }

  const doCreate = async (): Promise<void> => {
    if (!canCreate) return
    setBusy(newName)
    setError(null)
    setNote(null)
    try {
      const res = await window.api.createBranch(gitDir, newName)
      if (res.error) {
        setError(res.error)
        return
      }
      onSwitched()
      setOpen(false)
    } finally {
      setBusy(null)
    }
  }

  const renderRow = (b: BranchInfo): React.JSX.Element => {
    const target = checkoutName(b)
    const blockedElsewhere = b.isCheckedOut && !b.isCurrent
    const disabled = b.isCurrent || blockedElsewhere || busy !== null
    return (
      <button
        key={b.name}
        type="button"
        disabled={disabled}
        onClick={() => void doSwitch(target, false)}
        aria-current={b.isCurrent || undefined}
        title={b.name}
        className={`flex w-full items-center gap-2 py-1.5 pl-7 pr-3 text-left text-xs transition focus-visible:bg-hover focus-visible:outline-hidden ${
          disabled ? 'cursor-default text-fgmuted' : 'text-fg hover:bg-hover'
        }`}
      >
        <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center text-accent">
          {b.isCurrent && <CheckIcon size={13} />}
        </span>
        <span className="truncate">{b.isRemote ? target : b.name}</span>
        {b.isCurrent && <span className="ml-auto shrink-0 text-fgmuted">{t('branch.current')}</span>}
        {blockedElsewhere && (
          <span className="ml-auto shrink-0 text-warn/80">{t('branch.inUse')}</span>
        )}
        {busy === target && (
          <span className="ml-auto shrink-0 text-fgmuted">{t('branch.switching')}</span>
        )}
      </button>
    )
  }

  const renderGroup = (key: string, label: string, items: BranchInfo[]): React.JSX.Element => {
    // While searching, keep every group open so matches are never hidden.
    const isOpen = !collapsed.has(key) || query.trim().length > 0
    return (
      <div key={key}>
        <button
          type="button"
          onClick={() => toggleGroup(key)}
          aria-expanded={isOpen}
          className="flex w-full items-center gap-1.5 px-2 py-1 text-left text-[11px] font-medium uppercase tracking-wide text-fgmuted transition hover:text-fgdim focus-visible:bg-hover focus-visible:outline-hidden"
        >
          <ChevronIcon size={10} direction={isOpen ? 'down' : 'right'} className="shrink-0" />
          <span className="truncate">{label}</span>
          <span className="ml-auto shrink-0 tabular-nums">{items.length}</span>
        </button>
        {isOpen && items.map(renderRow)}
      </div>
    )
  }

  return (
    <div ref={ref} className="app-no-drag relative flex items-center">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        title={`${t('branch.switch')}: ${currentBranch}`}
        aria-label={`${t('branch.switch')}: ${currentBranch}`}
        aria-haspopup="dialog"
        aria-expanded={open}
        className="font-mono-ui flex h-7 min-w-0 max-w-64 items-center gap-1.5 rounded-md border border-edge bg-panel px-2 text-xs font-medium text-fgdim shadow-xs transition hover:bg-hover hover:text-fg aria-expanded:bg-hover focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-accent"
      >
        <BranchIcon className="block h-3.5 w-3.5 shrink-0" />
        <span className="truncate">{currentBranch}</span>
        <ChevronIcon size={10} className="shrink-0 text-fgmuted" />
      </button>

      {open && (
        <div
          ref={panelRef}
          role="dialog"
          aria-label={t('branch.switch')}
          className="solid-surface absolute left-0 top-full z-50 mt-1 flex max-h-[60vh] w-72 flex-col overflow-hidden rounded-lg border border-edge bg-panel shadow-xl"
        >
          <div className="border-b border-edge p-1.5">
            <input
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                // Enter creates the typed branch; ArrowDown hops into the list.
                if (e.key === 'Enter' && canCreate && busy === null) {
                  e.preventDefault()
                  void doCreate()
                } else if (e.key === 'ArrowDown') {
                  e.preventDefault()
                  panelRef.current?.querySelector<HTMLButtonElement>('[data-branch-list] button:not(:disabled)')?.focus()
                }
              }}
              placeholder={t('branch.search')}
              aria-label={t('branch.search')}
              className="h-7 w-full rounded-md border border-edge bg-bar px-2 text-xs text-fg placeholder:text-fgmuted focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-accent/50"
              autoComplete="off"
              spellCheck={false}
            />
          </div>

          <div
            data-branch-list
            className="min-h-0 flex-1 overflow-y-auto py-1"
            onKeyDown={(e) => {
              // Arrow keys rove the rows; ArrowUp off the top returns to the search.
              if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
              e.preventDefault()
              const rows = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'))
              const idx = rows.indexOf(document.activeElement as HTMLButtonElement)
              const next = e.key === 'ArrowDown' ? rows[Math.min(idx + 1, rows.length - 1)] : rows[idx - 1]
              if (next) next.focus()
              else panelRef.current?.querySelector('input')?.focus()
            }}
          >
            {branches === null ? (
              <div role="status" className="px-3 py-2 text-xs text-fgmuted">{t('branch.loading')}</div>
            ) : filtered.length === 0 ? (
              <div className="px-3 py-2 text-xs text-fgmuted">{t('branch.none')}</div>
            ) : groups.remotes.length === 0 ? (
              // No remotes: keep the flat list, no group chrome.
              groups.local.map(renderRow)
            ) : (
              <>
                {groups.local.length > 0 &&
                  renderGroup('local', t('branch.localGroup'), groups.local)}
                {groups.remotes.map(([remote, items]) => renderGroup(remote, remote, items))}
              </>
            )}
          </div>

          {canCreate && (
            <button
              type="button"
              onClick={() => void doCreate()}
              disabled={busy !== null}
              className="flex w-full items-center gap-2 border-t border-edge px-3 py-1.5 text-left text-xs text-fg transition hover:bg-hover focus-visible:bg-hover focus-visible:outline-hidden disabled:opacity-50"
            >
              <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center text-accent">
                <PlusIcon size={13} />
              </span>
              <span className="truncate">
                {busy === newName
                  ? t('branch.creating')
                  : t('branch.createFrom', { branch: newName, from: currentBranch })}
              </span>
            </button>
          )}

          {(conflict || note || error) && (
            <div className="space-y-2 border-t border-edge p-2">
              {conflict && (
                <Notice tone="warn">
                  <p>{t('branch.dirtyBody', { branch: conflict })}</p>
                  <div className="mt-2 flex justify-end gap-2">
                    <Button type="button" variant="ghost" size="sm" onClick={() => setConflict(null)}>
                      {t('common.cancel')}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      loading={busy === conflict}
                      disabled={busy !== null}
                      onClick={() => void doSwitch(conflict, true)}
                    >
                      {t('branch.stashAndSwitch')}
                    </Button>
                  </div>
                </Notice>
              )}
              {note && <Notice tone="info">{note}</Notice>}
              {error && <Notice tone="danger">{t('branch.switchFailed', { message: error })}</Notice>}
            </div>
          )}
        </div>
      )}
    </div>
  )
}
