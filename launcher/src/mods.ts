import { icons } from './controls'
import { t } from './i18n'
import { esc, renderSwitch } from './ui'

type ModFile = { name: string; enabled: boolean; conflict: boolean }
type NativeMod = ModFile & { path: string; folder: string; shadowed: boolean; viaViceHook: boolean }
type Vise = {
  version?: string | null
  enabled: boolean; canToggle: boolean; pluginsDir: string; scriptsDir: string
  watch: boolean; plugins: ModFile[]; scripts: ModFile[]
}
export interface ModList {
  folders: { path: string; exists: boolean; default: boolean; fromEnv: boolean }[]
  mods: NativeMod[]
  noMods: boolean
  warnings: string[]
  vise: Vise | null
}

// Each row is bound to the exact file shown. A rescan or reordering never
// retargets a click to another file at the same position.
export type ModChange =
  | { kind: 'native' | 'vise' }
  | { kind: 'file'; path: string }
  | { kind: 'plugin' | 'script'; name: string }

export interface ViseBundle {
  version: string
  name: string
  size: number
  sha256: string
}
export interface ViseOffer {
  installed: string
  latest: ViseBundle
  baseline: ViseBundle | null
  keys: boolean
  compatible: boolean
}
export interface ViseUpdate {
  exe: string
  version: string
  busy?: 'check' | 'install'
  offer?: ViseOffer
  error?: string
  backup?: string
}

function renderViseUpdate(vise: Vise, update: ViseUpdate, busy: boolean): string {
  const { offer, error, backup } = update
  const version = vise.version
  const available = offer && (offer.baseline || !offer.compatible)
  const detail = update.busy === 'install' ? t('Updating…')
    : update.busy === 'check' ? t('Checking…')
    : error ? error
    : !version ? t('Check the VISE installation.')
    : available ? t('Available') + ' · VISE ' + offer.latest.version
    : offer ? t("You're up to date") : ''
  return `<div class="mod-head vise-update">
    <div role="status" aria-live="polite">
      <strong>VISE${version ? ' ' + esc(version) : ''}${offer?.keys ? ' · Keys' : ''}</strong>
      <p class="setting-desc${error ? ' mod-warning' : ''}">${esc(detail)}</p>
      ${offer && !offer.compatible ? `<p class="setting-desc mod-warning">${esc(t('A matching Keys build is required. Your files are unchanged.'))}</p>` : ''}
      ${backup ? `<bdi class="mod-path" dir="ltr">${esc(t('Backups'))} · ${esc(backup)}</bdi>` : ''}
    </div>
    <div class="mod-buttons">
      <button class="btn sm" id="vise-check" data-action="vise-check" ${update.busy || !version ? 'disabled' : ''}>${icons.refresh}${esc(t('Check for updates'))}</button>
      ${offer?.baseline && offer.compatible && !error ? `<button class="btn sm primary" id="vise-install" data-action="vise-install" ${busy || update.busy || !vise.canToggle ? 'disabled' : ''}>${esc(t('Update v{0}', offer.latest.version))}</button>` : ''}
    </div>
  </div>`
}

export function renderMods(list: ModList | undefined, extra: string, nativeOff: boolean, busy: boolean, update?: ViseUpdate) {
  const refresh = `<button class="btn sm" id="mods-refresh" data-action="mods-refresh">${icons.refresh}${esc(t('Refresh'))}</button>`
  if (!list) return `<div class="mod-head">${refresh}</div>`
  function folder(kind: string, path: string, title: string) {
    return `<div class="mod-folder">
      <div><strong>${esc(title)}</strong><bdi class="mod-path" dir="ltr">${esc(path)}</bdi></div>
      <button class="btn sm" data-action="mods-open" data-folder="${kind}" id="mods-open-${kind}">${icons.folder}${esc(t('Open folder'))}</button>
    </div>`
  }
  function row(label: string, change: ModChange, checked: boolean, note = '', locked = false) {
    const key = encodeURIComponent(JSON.stringify(change))
    return `<label class="mod-row"><span><bdi>${esc(label)}</bdi>${note ? `<small>${esc(note)}</small>` : ''}</span>
      ${renderSwitch('mod', key, label, checked, busy || locked)}</label>`
  }
  const disabled = nativeOff || list.noMods
  const paused = t('Inactive')
  const conflict = t('File conflict')
  const native = list.folders.map(dir => {
    const kind = dir.default ? 'default' : 'extra'
    const title = dir.fromEnv ? 'LARP_MODS_DIR' : dir.default ? t('Mods folder') : t('Extra mods folder')
    const files = list.mods.filter(file => file.folder === dir.path)
    return folder(kind, dir.path, title) + files.map(file => {
      const note = file.conflict ? conflict : file.shadowed ? t('Duplicate name') : disabled ? paused : file.viaViceHook ? 'ViceHook' : ''
      return row(file.name, { kind: 'file', path: file.path }, file.enabled, note, file.conflict)
    }).join('')
  }).join('')
  const vise = list.vise
  function group(kind: 'plugin' | 'script', path: string, files: ModFile[]) {
    const title = kind === 'plugin' ? t('Plugins') : t('Scripts')
    const inactive = !vise?.enabled || (kind === 'script' &&
      !vise.plugins.some(file => file.enabled && file.name.toLowerCase() === 'vise-luau.asi'))
    return folder(kind + 's', path, title) + files.map(file =>
      row(file.name, { kind, name: file.name }, file.enabled, file.conflict ? conflict : inactive ? paused : '', file.conflict),
    ).join('')
  }
  const visePanel = vise ? `
    <section class="card">
      ${row('VISE', { kind: 'vise' }, vise.enabled, vise.canToggle ? '' : t('Check the VISE installation.'), !vise.canToggle)}
      ${update ? renderViseUpdate(vise, update, busy) : ''}
      ${group('plugin', vise.pluginsDir, vise.plugins)}
      ${group('script', vise.scriptsDir, vise.scripts)}
      ${vise.scripts.length ? `<p class="setting-desc">${esc(t('Scripts require vise-luau.asi.'))} ${vise.watch ? '' : esc(t('Live reload is off.'))}</p>` : ''}
    </section>` : ''
  return `<div class="mods-page">
    <div class="mod-head"><p class="setting-desc">${esc(t('Only add mods you trust. Copy .dll or .asi files directly into the mods folder.'))}</p>${refresh}</div>
    ${busy ? `<p class="callout" role="status">${esc(t('Stop the current operation before changing mods.'))}</p>` : ''}
    ${list.warnings.length ? `<details class="mod-warning"><summary>${esc(t('Check your mod folders.'))}</summary>
      ${list.warnings.map(warning => `<bdi class="mod-path">${esc(warning)}</bdi>`).join('')}</details>` : ''}
    <section class="card">
      ${row(t('Native mods'), { kind: 'native' }, !disabled, list.noMods ? 'LARP_NO_MODS=1' : '', list.noMods)}
      ${native || `<p class="setting-desc">${esc(t('Check the game folder and VODKA core in Settings → Folders.'))}</p>`}
      ${list.mods.length === 0 ? `<p class="setting-desc">${esc(t('No native mods found.'))}</p>` : ''}
      <div class="mod-head">
        <div><strong>${esc(t('Extra mods folder'))}</strong>
          <p class="setting-desc">${esc(t('Optional. Mods here load first.'))}</p>
          ${extra && !list.folders.some(f => f.path === extra) ? `<bdi class="mod-path" dir="ltr">${esc(extra)}</bdi>` : ''}
        </div>
        <div class="mod-buttons">
          ${extra ? `<button id="mods-clear" class="btn sm" data-action="mods-clear" ${busy ? 'disabled' : ''}>${esc(t('Clear'))}</button>` : ''}
          <button id="mods-browse" class="btn sm" data-action="mods-browse" ${busy ? 'disabled' : ''}>${esc(t('Browse'))}</button>
        </div>
      </div>
    </section>
    ${visePanel}
    <div class="mod-head"><p class="setting-desc">${esc(t('Check Logs for mods that failed to load.'))}</p>
      <button class="btn sm" data-tab="Logs">${esc(t('Logs'))}</button></div>
  </div>`
}
