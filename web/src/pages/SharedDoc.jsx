import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Search as SearchIcon, X } from 'lucide-react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { api, timeAgo } from '../api';
import Editor from '../editor/Editor';
import { Spinner } from '../components/ui';
import { CollectionIcon, DocIcon } from '../components/icons';
import { Logo } from './Login';
import { t } from '../i18n';
import { getProductName } from '../prefs';
import { contextToHtml } from './Search';

/** "/doc/some-title-AbC123defg" → "AbC123defg" */
const urlIdOf = (href) => /^\/doc\/(?:.*-)?([A-Za-z0-9]{10})(?:[#?].*)?$/.exec(href || '')?.[1];

function addMeta(name, content) {
  const m = document.createElement('meta');
  m.name = name;
  m.content = content;
  document.head.appendChild(m);
  return m;
}

/** Address of a document of the link: the link itself for its root document */
const sharedUrl = (shareId, share, node) => (node.id === share.rootId ? `/s/${shareId}` : `/s/${shareId}/doc/${node.urlId}`);

/** The documents of the link, nested as in the workspace */
function SharedTree({ nodes, parentId, shareId, share, currentId, depth = 0 }) {
  const children = nodes.filter((n) => (n.parentDocumentId || null) === parentId);
  if (!children.length) return null;
  return (
    <ul className="shared-tree-list">
      {children.map((n) => {
        const to = sharedUrl(shareId, share, n);
        return (
          <li key={n.id}>
            <Link to={to} className={`shared-tree-link ${n.id === currentId ? 'active' : ''}`} style={{ paddingLeft: 8 + depth * 14 }}>
              {n.emoji && <span className="shared-tree-emoji">{n.emoji}</span>}
              <span className="shared-tree-title">{n.title || t('Untitled')}</span>
            </Link>
            <SharedTree nodes={nodes} parentId={n.id} shareId={shareId} share={share} currentId={currentId} depth={depth + 1} />
          </li>
        );
      })}
    </ul>
  );
}

export default function SharedDoc() {
  const { shareId, docId } = useParams();
  const navigate = useNavigate();
  const [data, setData] = useState(null);
  const [error, setError] = useState(null);

  useEffect(() => {
    // the address of the link must not leak through the Referer header
    const m = addMeta('referrer', 'no-referrer');
    return () => m.remove();
  }, []);

  useEffect(() => {
    setError(null);
    api('documents.info', { shareId, id: docId })
      .then((d) => {
        setData(d);
        // a link to a collection opens on the collection itself
        document.title = d.document ? d.document.title || t('Untitled') : d.collection?.name || '';
        window.scrollTo(0, 0);
      })
      .catch((e) => {
        // links for the organization: sign in, then come back here
        if (e.status === 401) {
          const back = window.location.pathname;
          navigate(`/login?redirect=${encodeURIComponent(back)}`, { replace: true });
          return;
        }
        setError(e);
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shareId, docId]);

  // public links stay out of search engines unless the link allows it
  const indexable = !!data?.share?.allowIndexing;
  useEffect(() => {
    if (!data || indexable) return undefined;
    const m = addMeta('robots', 'noindex, nofollow');
    return () => m.remove();
  }, [data, indexable]);

  const tree = useMemo(() => data?.tree || [], [data]);
  const inTree = useMemo(() => new Map(tree.map((n) => [n.urlId, n])), [tree]);

  if (error)
    return (
      <div className="centered-page">
        <h2>{error.status === 403 ? t('No access') : t('Not found')}</h2>
        <p className="muted">
          {error.status === 403
            ? t('Only the people of the organization can read this document. Sign in with your work account.')
            : error.message}
        </p>
        {error.status === 403 && (
          <Link to={`/login?redirect=${encodeURIComponent(window.location.pathname)}`}>{t('Sign in with another account')}</Link>
        )}
      </div>
    );
  if (!data)
    return (
      <div className="centered-page">
        <Spinner />
      </div>
    );
  const doc = data.document;
  const share = data.share;
  const collection = data.collection;
  const withTree = tree.length > 1 || !!collection;

  // links to documents of the link stay inside it
  const onClick = (e) => {
    const a = e.target.closest?.('a[href]');
    const id = a && urlIdOf(a.getAttribute('href'));
    const node = id && inTree.get(id);
    if (!node || e.metaKey || e.ctrlKey || e.shiftKey) return;
    // before the editor, which would open the workspace page of the document
    e.preventDefault();
    e.stopPropagation();
    navigate(sharedUrl(shareId, share, node));
  };

  return (
    <div className="shared-page">
      <header className="shared-header">
        <span className="shared-brand">
          <Logo size={22} /> {data.team.name}
        </span>
      </header>
      <div className={`shared-body ${withTree ? 'with-tree' : ''}`}>
        {withTree && (
          <nav className="shared-tree" aria-label={t('Documents')}>
            {collection && (
              <Link to={`/s/${shareId}`} className={`shared-tree-link shared-tree-home ${doc ? '' : 'active'}`}>
                <CollectionIcon collection={collection} size={16} />
                <span className="shared-tree-title">{collection.name}</span>
              </Link>
            )}
            <SharedSearch shareId={shareId} share={share} currentId={doc?.id}>
              <SharedTree nodes={tree} parentId={null} shareId={shareId} share={share} currentId={doc?.id} />
            </SharedSearch>
          </nav>
        )}
        {doc ? (
          <article className={`document ${doc.fullWidth ? 'full-width' : ''}`} onClickCapture={onClick}>
            <h1 className="document-title-static">
              {doc.emoji && <span className="title-emoji">{doc.emoji}</span>}
              {doc.title || t('Untitled')}
            </h1>
            {share.showLastUpdated && doc.updatedAt && (
              <div className="document-meta">{t('Last updated {time}', { time: timeAgo(doc.updatedAt) })}</div>
            )}
            <Editor key={doc.id} value={doc.text} editable={false} documentId={doc.id} />
          </article>
        ) : (
          <SharedCollection collection={collection} tree={tree} shareId={shareId} share={share} onClick={onClick} />
        )}
      </div>
      <footer className="shared-footer">
        {t('Powered by')} <strong>{getProductName()}</strong>
      </footer>
    </div>
  );
}

/** Home page of a link to a collection: its name, its description and its documents */
function SharedCollection({ collection, tree, shareId, share, onClick }) {
  const top = tree.filter((n) => !n.parentDocumentId);
  return (
    <article className="document" onClickCapture={onClick}>
      <div className="collection-hero">
        <CollectionIcon collection={collection} size={40} />
        <h1 className="page-title">{collection.name}</h1>
      </div>
      {collection.description?.trim() && (
        <div className="collection-description">
          <Editor key={collection.id} value={collection.description} editable={false} />
        </div>
      )}
      {top.length === 0 ? (
        <p className="muted">{t('This collection has no published documents yet.')}</p>
      ) : (
        <ul className="shared-collection-list">
          {top.map((n) => (
            <li key={n.id}>
              <Link to={sharedUrl(shareId, share, n)} className="shared-collection-link">
                <DocIcon doc={n} size={18} />
                <span>{n.title || t('Untitled')}</span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </article>
  );
}

/** Search in the documents of the link; while there is a query its results replace the tree (children) */
function SharedSearch({ shareId, share, currentId, children }) {
  const [query, setQuery] = useState('');
  const [results, setResults] = useState(null);
  const [error, setError] = useState(false);
  const seq = useRef(0);
  useEffect(() => {
    const q = query.trim();
    if (!q) {
      setResults(null);
      return undefined;
    }
    const n = ++seq.current;
    const timer = setTimeout(() => {
      api('shares.search', { shareId, query: q })
        .then((r) => {
          if (n !== seq.current) return;
          setResults(r);
          setError(false);
        })
        .catch(() => n === seq.current && setError(true));
    }, 250);
    return () => clearTimeout(timer);
  }, [query, shareId]);
  // a new page: back to the tree
  useEffect(() => setQuery(''), [currentId]);
  const searching = !!query.trim();
  return (
    <>
      <div className="shared-search">
        <SearchIcon size={14} className="muted" />
        <input
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => e.key === 'Escape' && setQuery('')}
          placeholder={t('Search…')}
          aria-label={t('Search in these documents')}
        />
        {searching && (
          <button className="shared-search-clear" onClick={() => setQuery('')} title={t('Clear')} aria-label={t('Clear')}>
            <X size={14} />
          </button>
        )}
      </div>
      {!searching ? (
        children
      ) : error ? (
        <div className="muted small shared-search-empty">{t('The search failed, try again.')}</div>
      ) : results === null ? (
        <div className="shared-search-empty">
          <Spinner />
        </div>
      ) : results.length === 0 ? (
        <div className="muted small shared-search-empty">{t('No documents found for “{query}”', { query: query.trim() })}</div>
      ) : (
        <ul className="shared-tree-list">
          {results.map((r) => (
            <li key={r.id}>
              <Link to={sharedUrl(shareId, share, r)} className="shared-search-result">
                <span className="shared-search-title">
                  {r.emoji && <span className="shared-tree-emoji">{r.emoji}</span>}
                  {r.title || t('Untitled')}
                </span>
                {r.context && <span className="shared-search-context" dangerouslySetInnerHTML={{ __html: contextToHtml(r.context) }} />}
              </Link>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
