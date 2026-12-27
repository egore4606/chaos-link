import { offerTitle, type Page } from './ui'

/** The offered version: what it is, the button that installs it, and how far that has come. */
export function UpdateNotice({ onHide, ...page }: Page & { onHide?(): void }) {
  const { state: { updateAvailable: offer, updateProgress: progress }, t } = page
  if (!offer) return null
  const [title, text] = progress?.kind === 'downloading' ? [t.notices.downloading(progress.percent), t.notices.downloadingText]
    : progress?.kind === 'installing' ? [t.notices.installing, t.notices.installingText]
      : progress?.kind === 'failed' ? [t.notices.updateFailed, t.notices.updateFailures[progress.reason]]
        : [offerTitle(offer, t), offer.backToStable ? t.notices.backToStableText : offer.beta ? t.notices.updateBetaText : t.notices.updateText]
  const busy = progress?.kind === 'downloading' || progress?.kind === 'installing'
  return <section className={'notice update ' + (progress?.kind === 'failed' ? 'bad' : 'info')}>
    <div><b>{title}</b><p role={progress ? 'status' : undefined}>{text}</p></div>
    {busy ? <progress aria-label={title} max={100} value={progress.kind === 'downloading' ? progress.percent : undefined}/>
      : <div className="actions"><UpdateButton {...page} className="chip strong"/>{onHide && <button className="chip" onClick={onHide}>{t.hide}</button>}</div>}
  </section>
}

/** Installs the offered version, or opens its page when the app cannot do it itself. */
export function UpdateButton({ state: { updateAvailable: offer, updateProgress: progress }, t, api, run, className }: Page & { className: string }) {
  if (!offer) return null
  const byHand = <button className={className} onClick={() => void run(api.openUpdatePage())}>{progress?.kind === 'failed' ? t.notices.byHand : t.notices.download}</button>
  if (!offer.canInstall) return byHand
  const failed = progress?.kind === 'failed'
  return <><button className={className} disabled={progress !== null && !failed} onClick={() => void run(api.installUpdate())}>{failed ? t.room.retry : t.notices.updateInstall}</button>{failed && byHand}</>
}
