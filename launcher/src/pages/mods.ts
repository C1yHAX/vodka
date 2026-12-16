import { confirmAction } from '../confirm'
import { t } from '../i18n'
import { esc } from '../ui'
import { setNotice } from '../feedback'
import { renderMods, type ModChange, type ModList, type ViseOffer, type ViseUpdate } from '../mods'
import { saveConfig } from '../persistence'
import { el, formatBytes, isBusyProcess } from '../render'
import { state } from '../state'
import { type Page, views } from '../views'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'

function modsLocked(): boolean {
  return state.modsBusy || isBusyProcess() || state.stopping || state.runtimeBusy || state.updateInstalling
}

let update: ViseUpdate | undefined
let checkedAt = 0
const supportsViseUpdate = () => state.boot.platform?.updateMode === 'automatic'

function redrawMods(): void {
  if (state.tab === 'Mods') views.renderPane()
}

function currentUpdate(): ViseUpdate | undefined {
  return update?.exe === state.config.paths.larpExe && update?.version === state.mods?.vise?.version ? update : undefined
}

async function checkVise(manual = false): Promise<void> {
  const version = state.mods?.vise?.version
  if (!supportsViseUpdate() || !version || update?.busy === 'install') return
  if (currentUpdate() && (update?.busy || (!manual && Date.now() - checkedAt < 15 * 60_000))) return
  checkedAt = Date.now()
  const request: ViseUpdate = { exe: state.config.paths.larpExe, version, busy: 'check' }
  update = request
  redrawMods()
  try {
    const offer = await invoke<ViseOffer>('check_vise_update', { larpExe: request.exe })
    if (offer.installed !== version) throw new Error(t('Check the VISE installation.'))
    request.offer = offer
  } catch (error) {
    request.error = String(error)
  } finally {
    request.busy = undefined
    if (currentUpdate() === request) redrawMods()
  }
}

async function installVise(): Promise<void> {
  const request = currentUpdate()
  const offer = request?.offer
  if (modsLocked() || !request || request.busy || request.error || !offer?.compatible || !offer.baseline || !state.mods?.vise?.canToggle) return
  const title = 'VISE ' + offer.installed + ' → ' + offer.latest.version + (offer.keys ? ' · Keys' : '')
  const archives = [offer.latest, offer.baseline].map(b =>
    `<li><bdi dir="ltr" class="mod-path">${esc(b.name)} · ${esc(formatBytes(b.size))}</bdi></li>`).join('')
  if (!await confirmAction(title, `
    <p>github.com/letilav0/VISE</p><ul>${archives}</ul>
    <p>${esc(t('The older archive identifies original files. Changes are backed up before installation.'))}</p>
    <p>${esc(t('VODKA will verify the download against the SHA-256 checksum from {0}.', 'GitHub'))}</p>`, t('Download and install'))) return
  if (request !== currentUpdate() || modsLocked()) return
  await changeMods(async () => {
    request.busy = 'install'
    redrawMods()
    try {
      const backup = await invoke<string>('install_vise_update', { larpExe: request.exe, expected: offer })
      request.version = offer.latest.version
      request.offer = { ...offer, installed: request.version, baseline: null }
      request.backup = backup
      setNotice('VISE · ' + t('Installed v{0}', request.version))
    } catch (error) {
      request.error = String(error)
      throw error
    } finally {
      request.busy = undefined
    }
  })
}

async function refreshMods(): Promise<void> {
  const id = ++state.modsRequest
  const root = state.config.paths.larpExe
  const extra = state.config.paths.modsDir
  try {
    const next = await invoke<ModList>('list_mods', { config: state.config })
    if (id !== state.modsRequest || root !== state.config.paths.larpExe || extra !== state.config.paths.modsDir) return
    state.mods = next
    if (!next.vise) update = undefined
    if (state.tab === 'Mods') void checkVise()
    if (state.tab === 'Mods') views.renderPane()
  } catch (error) {
    if (id === state.modsRequest && state.tab === 'Mods') setNotice(error, true)
  }
}

async function changeMods(action: () => Promise<unknown>): Promise<void> {
  if (modsLocked()) { views.renderPane(); return }
  state.modsBusy = true
  ++state.modsRequest
  const focusId = document.activeElement?.id
  if (state.tab === 'Mods') views.renderPane()
  try {
    await action()
  } catch (error) {
    setNotice(error, true)
  } finally {
    state.modsBusy = false
    await refreshMods()
    if (state.tab === 'Mods' && focusId && document.activeElement === document.body) el(focusId)?.focus({ preventScroll: true })
  }
}

async function setMod(change: ModChange, enabled: boolean): Promise<void> {
  switch (change.kind) {
    case 'native': {
      const previous = state.config.launch.disableNativeMods
      state.config.launch.disableNativeMods = !enabled
      try { await saveConfig('Native mods') }
      catch (error) { state.config.launch.disableNativeMods = previous; throw error }
      break
    }
    case 'file':
      await invoke('toggle_mod', { config: state.config, path: change.path, enabled })
      break
    case 'vise':
      await invoke('toggle_vise', { config: state.config, enabled })
      break
    case 'plugin':
    case 'script':
      await invoke('toggle_vise_item', { config: state.config, kind: change.kind, name: change.name, enabled })
  }
}

async function chooseModFolder(clear: boolean): Promise<void> {
  const old = state.config.paths.modsDir
  const selected = clear ? '' : await open({ directory: true, multiple: false, defaultPath: old || undefined })
  if (typeof selected !== 'string') return
  state.config.paths.modsDir = selected ? await invoke<string>('check_mods_dir', { config: state.config, path: selected }) : ''
  try { await saveConfig('Extra mods folder') }
  catch (error) { state.config.paths.modsDir = old; throw error }
}

function renderModsPage(): string {
  return renderMods(state.mods, state.config.paths.modsDir, state.config.launch.disableNativeMods, modsLocked(),
    supportsViseUpdate() && state.mods?.vise ? currentUpdate() ?? { exe: state.config.paths.larpExe, version: state.mods.vise.version ?? '' } : undefined)
}

const modsPage: Page = {
  render: renderModsPage, restoreFocus: true,
}

async function runModAction(name: string, triggerBtn?: HTMLButtonElement): Promise<void> {
  switch (name) {
    case 'vise-check':
      await checkVise(true)
      break
    case 'vise-install':
      await installVise()
      break
    case 'mods-refresh':
      await refreshMods()
      break
    case 'mods-open':
      await invoke('open_mods_folder', { config: state.config, kind: triggerBtn?.dataset.folder })
      break
    case 'mods-clear':
    case 'mods-browse':
      await changeMods(() => chooseModFolder(name === 'mods-clear'))
      break
  }
}

export { changeMods, modsPage, refreshMods, runModAction, setMod }
