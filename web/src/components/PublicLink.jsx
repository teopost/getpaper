import React, { useState } from 'react';
import { Building2, Copy, Globe } from 'lucide-react';
import { api, copyToClipboard, timeAgo } from '../api';
import { useApp } from '../store';
import { Avatar, Button, Field, Switch } from './ui';
import { useToast } from './Toast';
import { t } from '../i18n';

/**
 * The link (/s/…) of a document or of a whole collection, in the Share panel: turn it on and off,
 * who can open it, copy it, how many times it was opened, its options.
 * `subject`: { documentId } or { collectionId }. `share`: the link, null without one.
 * `blocked`: why a link can't be created now (for example an unpublished document), or null.
 */
export default function PublicLink({ subject, share, onChange, blocked = null }) {
  const { instance, team } = useApp();
  const domains = team.organizationDomains || '';
  const collection = !!subject.collectionId;
  // who a new link is for: the organization when its domains are set, the safer choice
  const [audience, setAudience] = useState(domains ? 'organization' : 'public');
  const [busy, setBusy] = useState(false);
  const toast = useToast();
  if (instance.allowPublicSharing === false)
    return <div className="muted small">{t('Public links have been disabled by the administrator.')}</div>;
  const toggle = async (on) => {
    setBusy(true);
    try {
      if (on) onChange(await api('shares.create', { ...subject, audience }));
      else {
        await api('shares.revoke', { id: share.id });
        onChange(null);
      }
    } catch (e) {
      toast(e.message, 'error');
    } finally {
      setBusy(false);
    }
  };
  const changeAudience = async (value) => {
    if (!share) return setAudience(value);
    try {
      onChange(await api('shares.update', { id: share.id, audience: value }));
    } catch (e) {
      toast(e.message, 'error');
    }
  };
  const forOrganization = (share ? share.audience : audience) === 'organization';
  const who = !share
    ? t('Only members of this workspace can view')
    : forOrganization
      ? collection
        ? t('People of {domains} can view the documents of this collection after signing in', { domains })
        : t('People of {domains} can view this document after signing in', { domains })
      : collection
        ? t('Anyone with the link can view the documents of this collection')
        : t('Anyone with the link can view this document');
  return (
    <>
      <div className="share-row">
        {forOrganization ? <Building2 size={20} className="muted" /> : <Globe size={20} className="muted" />}
        <div className="grow">
          <div className="share-title">{forOrganization ? t('Share with your organization') : t('Publish to internet')}</div>
          <div className="muted small">{who}</div>
        </div>
        <Switch checked={!!share} disabled={busy || (!share && !!blocked)} onChange={toggle} />
      </div>
      {blocked && !share && <div className="muted small">{blocked}</div>}
      {(domains || share?.audience === 'organization') && !blocked && (
        <Field label={t('Who can open the link')}>
          <select value={share ? share.audience : audience} onChange={(e) => changeAudience(e.target.value)} disabled={busy}>
            <option value="organization" disabled={!domains}>
              {t('People of {domains}, signed in', { domains: domains || '-' })}
            </option>
            <option value="public">{t('Anyone with the link')}</option>
          </select>
        </Field>
      )}
      {share && (
        <div className="row gap">
          <input readOnly value={share.url} className="grow" onFocus={(e) => e.target.select()} />
          <Button
            variant="secondary"
            icon={<Copy size={14} />}
            onClick={async () => {
              await copyToClipboard(share.url);
              toast(forOrganization ? t('Link copied to clipboard') : t('Public link copied to clipboard'));
            }}
          >
            {t('Copy')}
          </Button>
        </div>
      )}
      {share && (
        <div className="muted small" title={share.lastAccessedAt ? new Date(share.lastAccessedAt).toLocaleString() : undefined}>
          {share.views > 0
            ? t(share.views === 1 ? 'Opened once, {time}' : 'Opened {count} times, last {time}', {
                count: share.views,
                time: timeAgo(share.lastAccessedAt),
              })
            : t('Nobody has opened the link yet')}
        </div>
      )}
      {share?.audience === 'organization' && <LinkReaders readers={share.readers || []} />}
      {share && <ShareOptions share={share} onChange={onChange} />}
    </>
  );
}

/** The people outside the workspace who opened a link for the organization */
function LinkReaders({ readers }) {
  const [all, setAll] = useState(false);
  if (!readers.length) return <div className="muted small">{t('Nobody outside the workspace has opened the link yet')}</div>;
  const shown = all ? readers : readers.slice(0, 5);
  return (
    <div className="doc-access">
      <div className="share-title">{t('Read through the link')}</div>
      {shown.map((r) => (
        <div key={r.id} className="member-row">
          <Avatar name={r.name} color={r.color} size={24} />
          <span className="member-name">{r.name}</span>
          <span className="muted small" title={new Date(r.lastViewedAt).toLocaleString()}>
            {timeAgo(r.lastViewedAt)}
          </span>
        </div>
      ))}
      {readers.length > shown.length && (
        <button className="link-btn muted small doc-access-more" onClick={() => setAll(true)}>
          {t('Show {count} more', { count: readers.length - shown.length })}
        </button>
      )}
    </div>
  );
}

/** Options of a public link, as in Outline; a link to a collection always has all of its documents */
function ShareOptions({ share, onChange }) {
  const toast = useToast();
  const set = async (field, value) => {
    try {
      onChange(await api('shares.update', { id: share.id, [field]: value }));
    } catch (e) {
      toast(e.message, 'error');
    }
  };
  const options = [
    ['includeChildDocuments', t('Include nested documents'), t('The documents inside this one can be read through the link too.')],
    ['allowIndexing', t('Search engine indexing'), t('Search engines may list the pages of the link.')],
    ['showLastUpdated', t('Show last modified'), t('Show when the document was last changed.')],
  ]
    .filter(([field]) => field !== 'allowIndexing' || share.audience !== 'organization')
    .filter(([field]) => field !== 'includeChildDocuments' || !share.collectionId);
  return (
    <div className="share-options">
      {options.map(([field, label, hint]) => (
        <label key={field} className="share-option">
          <span className="grow">
            <span className="share-option-label">{label}</span>
            <span className="muted small">{hint}</span>
          </span>
          <Switch checked={!!share[field]} onChange={(v) => set(field, v)} />
        </label>
      ))}
    </div>
  );
}
