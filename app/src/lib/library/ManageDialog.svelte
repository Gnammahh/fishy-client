<script lang="ts">
  /** The Manage box for one installed game (spec §6t). */
  import { untrack } from "svelte";
  import PixelButton from "$lib/ui/PixelButton.svelte";
  import { formatBytes } from "$lib/progress/progress";
  import { settings } from "$lib/settings/settings";
  import {
    addStartMenu,
    createShortcut,
    formatPlaytime,
    installed as installedStore,
    openGameFolder,
    piecesInEpic,
    removePiece,
    forgetGame,
    moveCheck,
    moveGame,
    moveProgress,
    moveStop,
    pickFolder,
    type MoveAsk,
    removeShortcut,
    setGameOptions,
    verifying,
    verifyRepair,
    verifyStart,
    verifyStop,
    type InstalledGame,
  } from "$lib/install/installs";
  import type { Game } from "./library";

  let {
    game,
    installed,
    running,
    hasDownload,
    sharedWithEpic,
    onuninstall,
    onclose,
  }: {
    game: Game;
    installed: InstalledGame;
    running: boolean;
    hasDownload: boolean;
    sharedWithEpic: boolean;
    onuninstall: () => void;
    onclose: () => void;
  } = $props();

  const LAUNCH_MAX = 1000;
  const TOO_LONG = "Keep it under 1000 characters.";

  // The newest record (shortcuts change after Create / Remove).
  const rec = $derived($installedStore.find((g) => g.app_name === game.app_name) ?? installed);
  const shortcuts = $derived(rec.options?.shortcuts ?? []);

  // The switches start from the saved record and are saved on every change.
  const first = untrack(() => installed.options);
  let autoUpdate = $state<boolean | null>(first?.auto_update ?? null);
  let priority = $state(first?.priority ?? false);
  let launchArgs = $state(first?.launch_args ?? "");
  let launchArgsOn = $state(first?.launch_args_on ?? false);
  let savedArgs = first?.launch_args ?? "";
  let launchError = $state<string | null>(null);
  let saveError = $state<string | null>(null);
  let shortcutError = $state<string | null>(null);
  let askStartMenu = $state(false);
  let verifyError = $state<string | null>(null);
  let folderError = $state<string | null>(null);
  let typing: ReturnType<typeof setTimeout> | undefined;

  const autoShown = $derived(autoUpdate ?? $settings.auto_update);
  const tooLong = (t: string) => [...t].length > LAUNCH_MAX;

  /** Saves everything; launch text that's too long keeps its last saved value. */
  async function save() {
    clearTimeout(typing);
    const ok = !tooLong(launchArgs);
    launchError = ok ? null : TOO_LONG;
    if (ok) savedArgs = launchArgs;
    saveError = await setGameOptions(game.app_name, { auto_update: autoUpdate, priority, launch_args: savedArgs, launch_args_on: launchArgsOn });
  }

  function typed(e: Event) {
    launchArgs = (e.currentTarget as HTMLTextAreaElement).value;
    clearTimeout(typing);
    if (tooLong(launchArgs)) {
      launchError = TOO_LONG;
      return;
    }
    launchError = null;
    typing = setTimeout(save, 500);
  }

  function leftBox() {
    if (tooLong(launchArgs)) launchError = TOO_LONG;
    else if (launchArgs !== savedArgs) void save();
  }

  // One shortcut action at a time (a double click must not make it twice).
  let shortcutBusy = $state(false);
  async function once(run: () => Promise<void>) {
    if (shortcutBusy) return;
    shortcutBusy = true;
    try {
      await run();
    } finally {
      shortcutBusy = false;
    }
  }
  const create = () =>
    once(async () => {
      shortcutError = await createShortcut(game.app_name);
      askStartMenu = !shortcutError;
    });
  const answerStartMenu = (yes: boolean) =>
    once(async () => {
      askStartMenu = false;
      if (yes) shortcutError = await addStartMenu(game.app_name);
    });
  const remove = () =>
    once(async () => {
      askStartMenu = false;
      shortcutError = await removeShortcut(game.app_name);
    });

  // Extra content (spec §6u): the game's add-on pieces, such as Fortnite's LEGO content.
  const pieces = $derived($installedStore.filter((g) => g.parent === game.app_name));
  let askRemove = $state<InstalledGame | null>(null);

  // Move (spec §6v): pick a folder, confirm, then progress with Stop.
  let movePicked = $state<string | null>(null);
  let askMove = $state<MoveAsk | null>(null);
  let moving = $state(false);
  let moveNote = $state<string | null>(null);
  let moveError = $state<string | null>(null);
  const movePercent = $derived($moveProgress && $moveProgress.app === game.app_name && $moveProgress.total > 0 ? Math.floor((100 * $moveProgress.done) / $moveProgress.total) : 0);

  async function chooseMove() {
    moveNote = moveError = null;
    askMove = null;
    const picked = await pickFolder().catch(() => null);
    if (!picked) return;
    const r = await moveCheck(game.app_name, picked);
    if (typeof r === "string") moveError = r;
    else {
      movePicked = picked;
      askMove = r;
    }
  }

  async function confirmMove() {
    if (!movePicked || moving) return;
    askMove = null;
    moving = true;
    const r = await moveGame(game.app_name, movePicked);
    moving = false;
    if (r.kind === "moved") moveNote = r.old_left ? "Moved. Some old files couldn't be deleted from the old folder." : "Moved.";
    else if (r.kind === "stopped") moveNote = `Move stopped. ${game.title} stays where it was.`;
    else moveError = r.message;
  }

  // Remove from Fishy Client, keeping the files (spec §6v).
  let askForget = $state(false);
  let forgetBusy = $state(false);
  let forgetError = $state<string | null>(null);
  async function confirmForget() {
    if (forgetBusy) return;
    forgetBusy = true;
    forgetError = await forgetGame(game.app_name);
    forgetBusy = false;
    if (forgetError) return;
    askForget = false;
    onclose();
  }
  // Pieces Epic's launcher still lists: removing them here would break the game, so the box
  // points to Epic's launcher instead (found with Fortnite: "Pak not found").
  let inEpic = $state<string[]>([]);
  $effect(() => {
    if (pieces.length === 0) return;
    const app = game.app_name;
    untrack(() => void piecesInEpic(app).then((list) => (inEpic = list)));
  });
  let pieceBusy = $state(false);
  let pieceError = $state<string | null>(null);
  async function confirmRemovePiece() {
    const piece = askRemove;
    if (!piece || pieceBusy) return;
    pieceBusy = true;
    pieceError = await removePiece(piece.app_name);
    pieceBusy = false;
    askRemove = null;
  }

  // Verify (spec §6t): this game's progress or result, or another game's check.
  const v = $derived($verifying);
  const mine = $derived(v && v.app === game.app_name ? v : null);
  const checking = $derived(mine && "done" in mine ? mine : null);
  const result = $derived(mine && "result" in mine ? mine.result : null);
  const otherChecking = $derived(!!v && v.app !== game.app_name && "done" in v);
  const verifyReason = $derived(
    running ? "Close the game first." : hasDownload ? "Finish or cancel its download first." : otherChecking ? "Another game is being checked." : null,
  );
  const n = (x: number) => x.toLocaleString("en-US");

  async function verify() {
    verifyError = await verifyStart(game.app_name);
  }
  async function repair() {
    verifyError = await verifyRepair(game.app_name);
  }

  let box: HTMLDivElement;
  $effect(() => {
    box?.focus();
  });
  // Closing the box saves launch text typed in the last half second.
  $effect(() => () => {
    clearTimeout(typing);
    if (launchArgs !== savedArgs && !tooLong(launchArgs)) void save();
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="overlay" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div
    class="box"
    role="dialog"
    aria-modal="true"
    aria-labelledby="manage-title"
    tabindex="-1"
    bind:this={box}
    onkeydown={(e) => e.key === "Escape" && onclose()}
  >
    <header>
      <h2 id="manage-title">{game.title}</h2>
      <button class="close" aria-label="Close" onclick={onclose}>✕</button>
    </header>

    <section class="panel">
      <label class="line">
        <span class="text">
          <span class="name" id="m-auto">Auto update</span>
          <span class="hint">Updates this game by itself when a new version is out.</span>
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-labelledby="m-auto"
          checked={autoShown}
          onchange={(e) => {
            autoUpdate = (e.currentTarget as HTMLInputElement).checked;
            void save();
          }}
        />
      </label>
    </section>

    <section class="panel">
      <label class="line">
        <span class="text">
          <span class="name" id="m-prio">Priority download</span>
          <span class="hint">When downloads wait in line, this game goes first.</span>
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-labelledby="m-prio"
          checked={priority}
          onchange={(e) => {
            priority = (e.currentTarget as HTMLInputElement).checked;
            void save();
          }}
        />
      </label>
    </section>

    <section class="panel">
      <div class="line">
        <span class="text">
          <span class="name">Shortcut</span>
          <span class="hint">
            {#if shortcuts.length > 1}On your desktop and in the Start menu{:else if shortcuts.length === 1}On your desktop{:else}Start this game from your desktop.{/if}
          </span>
        </span>
        {#if shortcuts.length > 0}
          <PixelButton variant="ghost" disabled={shortcutBusy} onclick={remove}>Remove</PixelButton>
        {:else}
          <PixelButton variant="ghost" disabled={shortcutBusy} onclick={create}>Create</PixelButton>
        {/if}
      </div>
      {#if askStartMenu}
        <div class="ask">
          <span>Also add it to the Start menu?</span>
          <PixelButton variant="ghost" disabled={shortcutBusy} onclick={() => answerStartMenu(false)}>No</PixelButton>
          <PixelButton disabled={shortcutBusy} onclick={() => answerStartMenu(true)}>Yes</PixelButton>
        </div>
      {/if}
      {#if shortcutError}<p class="error" role="alert">{shortcutError}</p>{/if}
    </section>

    <section class="panel">
      <div class="line">
        <span class="text">
          <span class="name">Installation</span>
          <span class="hint">Size: {formatBytes(rec.install_size)}</span>
        </span>
        <span class="buttons">
          <button
            class="icon"
            aria-label="Open game folder"
            title="Open game folder"
            onclick={async () => (folderError = await openGameFolder(game.app_name))}
          >
            <svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" shape-rendering="crispEdges">
              <path d="M1 3h5l1 2h8v8H1z" fill="none" stroke="currentColor" stroke-width="1.5" />
            </svg>
          </button>
          {#if !checking}
            <PixelButton variant="ghost" disabled={!!verifyReason} title={verifyReason ?? undefined} onclick={verify}>Verify</PixelButton>
          {/if}
          <PixelButton variant="ghost" disabled={running || moving} title={running ? "Close the game first." : undefined} onclick={chooseMove}>Move…</PixelButton>
          <PixelButton variant="danger" disabled={running} title={running ? "Close the game first." : undefined} onclick={onuninstall}
            >Uninstall</PixelButton
          >
        </span>
      </div>
      <!-- Its own row: with four buttons beside it, a long folder would break mid-word (spec §6v). -->
      <span class="path">{rec.install_path}</span>
      {#if checking}
        <div class="check" role="status">
          <span>Checking files… {n(checking.done)} / {n(checking.total)}</span>
          <span class="bar"><span style="width: {checking.total ? (100 * checking.done) / checking.total : 0}%"></span></span>
          <PixelButton variant="ghost" onclick={() => verifyStop(game.app_name)}>Stop</PixelButton>
        </div>
      {:else if result?.kind === "good"}
        <p class="ok" role="status">All files are fine.</p>
      {:else if result?.kind === "bad"}
        <div class="check" role="status">
          <span>{n(result.files)} {result.files === 1 ? "file is" : "files are"} missing or damaged ({formatBytes(result.bytes)}).</span>
          <PixelButton onclick={repair}>Download them</PixelButton>
        </div>
      {:else if result?.kind === "error"}
        <p class="error" role="alert">{result.message}</p>
      {/if}
      {#if askMove}
        <div class="ask">
          <span
            >Move {game.title} to {askMove.target}?{#if !askMove.same_drive}{" "}It copies {formatBytes(askMove.size)}, which can take a while.{/if}{#if sharedWithEpic}{" "}Epic's launcher won't find it in the new place.{/if}</span
          >
          <PixelButton variant="ghost" onclick={() => (askMove = null)}>Cancel</PixelButton>
          <PixelButton onclick={confirmMove}>Move</PixelButton>
        </div>
      {/if}
      {#if moving}
        <div class="check" role="status">
          <span>Moving… {movePercent}%</span>
          <span class="bar"><span style="width: {movePercent}%"></span></span>
          <PixelButton variant="ghost" onclick={() => moveStop(game.app_name)}>Stop</PixelButton>
        </div>
      {/if}
      {#if moveNote}<p class="ok" role="status">{moveNote}</p>{/if}
      {#if moveError}<p class="error" role="alert">{moveError}</p>{/if}
      <button
        class="text-btn"
        disabled={running || forgetBusy}
        title={running ? "Close the game first." : undefined}
        onclick={() => {
          forgetError = null;
          askForget = true;
        }}>Remove from Fishy Client</button
      >
      {#if askForget}
        <div class="ask">
          <span
            >Fishy Client forgets {game.title}. Its files stay in {rec.install_path}; add it back any time with Locate.{#if sharedWithEpic}{" "}Epic's launcher keeps it.{/if}</span
          >
          <PixelButton variant="ghost" disabled={forgetBusy} onclick={() => (askForget = false)}>Keep it</PixelButton>
          <PixelButton disabled={forgetBusy} onclick={confirmForget}>Forget it</PixelButton>
        </div>
      {/if}
      {#if forgetError}<p class="error" role="alert">{forgetError}</p>{/if}
      {#if verifyError}<p class="error" role="alert">{verifyError}</p>{/if}
      {#if folderError}<p class="error" role="alert">{folderError}</p>{/if}
      {#if formatPlaytime(rec.playtime_secs)}<p class="hint">{formatPlaytime(rec.playtime_secs)}</p>{/if}
      {#if sharedWithEpic}<p class="hint">Also in Epic's launcher. Updating in one may make the other update again.</p>{/if}
    </section>

    {#if pieces.length > 0}
      <section class="panel">
        <span class="name">Extra content</span>
        {#each pieces as piece (piece.app_name)}
          <div class="line">
            <span class="text">
              <span>{piece.title}</span>
              <span class="hint">{formatBytes(piece.install_size)}</span>
              {#if inEpic.includes(piece.app_name)}
                <span class="hint">Remove it in Epic's launcher: Library, then the game's ⋯, Manage, Optional content.</span>
              {/if}
            </span>
            {#if !inEpic.includes(piece.app_name)}
              <PixelButton
                variant="ghost"
                label="Remove {piece.title}"
                disabled={running || pieceBusy}
                title={running ? "Close the game first." : undefined}
                onclick={() => {
                  pieceError = null;
                  askRemove = piece;
                }}>Remove</PixelButton
              >
            {/if}
          </div>
          {#if askRemove?.app_name === piece.app_name}
            <div class="ask">
              <span
                >Remove {piece.title}? Its files are deleted ({formatBytes(piece.install_size)}) and Fishy Client stops updating it. To get it back, install
                it with Epic's launcher.</span
              >
              <PixelButton variant="ghost" disabled={pieceBusy} onclick={() => (askRemove = null)}>Keep it</PixelButton>
              <PixelButton variant="danger" disabled={pieceBusy} onclick={confirmRemovePiece}>Remove</PixelButton>
            </div>
          {/if}
        {/each}
        {#if pieceError}<p class="error" role="alert">{pieceError}</p>{/if}
      </section>
    {/if}

    <section class="panel">
      <label class="line">
        <span class="text">
          <span class="name" id="m-launch">Launch options</span>
          <span class="hint">Extra words added when the game starts, like -windowed.</span>
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-labelledby="m-launch"
          checked={launchArgsOn}
          onchange={(e) => {
            launchArgsOn = (e.currentTarget as HTMLInputElement).checked;
            void save();
          }}
        />
      </label>
      <textarea
        aria-label="Launch options text"
        rows="2"
        spellcheck="false"
        value={launchArgs}
        oninput={typed}
        onblur={leftBox}
        class:off={!launchArgsOn}
      ></textarea>
      {#if launchError}<p class="error" role="alert">{launchError}</p>{/if}
    </section>
    {#if saveError}<p class="error" role="alert">{saveError}</p>{/if}
  </div>
</div>

<style>
  /* Starts under Fishy's title bar so its buttons stay usable (spec §6s). */
  .overlay {
    position: fixed;
    inset: var(--titlebar) 0 0 0;
    background: rgba(0, 0, 0, 0.6);
    display: grid;
    place-items: center;
    z-index: 20;
    padding: 16px;
  }
  .box {
    background: #05080c;
    border: 2px solid var(--aqua);
    box-shadow: 6px 6px 0 rgba(79, 227, 209, 0.15);
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - var(--titlebar) - 32px);
    box-sizing: border-box; /* padding and border count inside the cap */
    overflow-y: auto;
    padding: 18px 20px 20px;
    display: grid;
    gap: 10px;
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 4px;
  }
  h2 {
    margin: 0;
    font-family: var(--font-pixel);
    font-size: 20px;
    font-weight: 500;
    color: var(--aqua);
    letter-spacing: 0.04em;
  }
  .close {
    background: transparent;
    border: 0;
    color: var(--text-2);
    font-size: 16px;
    cursor: pointer;
    padding: 4px 6px;
  }
  .close:hover {
    color: var(--aqua);
  }
  .panel {
    background: var(--panel);
    border: 2px solid rgba(79, 227, 209, 0.18);
    padding: 12px 14px;
    display: grid;
    gap: 8px;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  label.line {
    cursor: pointer;
  }
  .text {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .name {
    font-family: var(--font-pixel);
    font-size: 15px;
    color: var(--text);
  }
  .hint,
  .path {
    font-size: 12.5px;
    color: var(--text-2);
    margin: 0;
  }
  .path {
    overflow-wrap: anywhere;
    font-variant-numeric: tabular-nums;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .icon {
    background: transparent;
    border: 2px solid rgba(79, 227, 209, 0.5);
    color: var(--aqua);
    padding: 5px 7px;
    display: grid;
    cursor: pointer;
  }
  .icon:hover {
    background: rgba(79, 227, 209, 0.15);
  }
  /* Square pixel switch: a block that slides, aqua when on. */
  input[role="switch"] {
    appearance: none;
    flex-shrink: 0;
    width: 40px;
    height: 20px;
    border: 2px solid var(--text-2);
    background: #000;
    position: relative;
    cursor: pointer;
    margin: 0;
  }
  input[role="switch"]::after {
    content: "";
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    background: var(--text-2);
    transition: left 0.12s steps(3);
  }
  input[role="switch"]:checked {
    border-color: var(--aqua);
  }
  input[role="switch"]:checked::after {
    left: 22px;
    background: var(--aqua);
  }
  input[role="switch"]:focus-visible,
  textarea:focus-visible {
    outline: 2px solid var(--orange);
    outline-offset: 2px;
  }
  textarea {
    font-family: Consolas, "Courier New", monospace;
    font-size: 13px;
    color: var(--text);
    background: #000;
    border: 2px solid rgba(79, 227, 209, 0.3);
    padding: 8px;
    resize: vertical;
  }
  textarea.off {
    color: var(--text-2);
  }
  .ask,
  .check {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 13.5px;
    color: var(--text);
  }
  .ask span {
    margin-right: auto;
  }
  .bar {
    flex: 1;
    min-width: 80px;
    height: 8px;
    border: 2px solid rgba(79, 227, 209, 0.4);
    display: block;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--aqua);
  }
  .ok {
    margin: 0;
    color: var(--success);
    font-size: 13.5px;
  }
  .error {
    margin: 0;
    color: var(--error);
    font-size: 13px;
  }
  /* A quiet action, below the main buttons (spec §6v). */
  .text-btn {
    justify-self: start;
    background: none;
    border: none;
    padding: 0;
    color: var(--text-2);
    font: inherit;
    font-size: 0.85em;
    text-decoration: underline;
    cursor: pointer;
  }
  .text-btn:hover:not(:disabled) {
    color: var(--aqua);
  }
  .text-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
