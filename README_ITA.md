# GetPaper

[English](README.md) · **Italiano**

**Sito del progetto:** https://getpaper.it · Licenza MIT · Immagine Docker: `ghcr.io/teopost/getpaper` · [Changelog](CHANGELOG.md)

Wiki / knowledge base ispirata a [Outline](https://github.com/outline/outline), con backend in **Rust** e
**workspace multipli** inclusi (in Outline sono una funzione a pagamento).

## Avvio rapido (immagine Docker)

L'immagine pubblicata su GitHub Container Registry (`ghcr.io/teopost/getpaper`, per amd64 e arm64) si avvia senza
scaricare i sorgenti:

```bash
mkdir getpaper && cd getpaper
curl -fsSLO https://raw.githubusercontent.com/teopost/getpaper/main/deploy/docker-compose.yml
curl -fsSL https://raw.githubusercontent.com/teopost/getpaper/main/.env.example -o .env
# imposta almeno URL e POSTGRES_PASSWORD in .env
docker compose up -d
```

Apri l'URL e crea il primo account: diventa il superadmin.

**Requisiti:** un host con Docker e Docker Compose (Linux amd64 o arm64). Il file Compose avvia anche PostgreSQL 16.
In produzione metti davanti alla porta 3000 un reverse proxy con HTTPS (ad esempio Caddy, nginx o Traefik) e imposta
`URL` con l'indirizzo pubblico HTTPS.

### Aggiornamento

```bash
docker compose pull && docker compose up -d
```

Le migrazioni del database vengono eseguite automaticamente all'avvio. Per aggiornamenti controllati imposta in `.env`
una release precisa invece di `latest`, ad esempio `GETPAPER_IMAGE=ghcr.io/teopost/getpaper:0.4.0`, e leggi il
[changelog](CHANGELOG.md) prima di passare a una versione successiva. Fai prima un backup.

Tag dell'immagine: `latest` (ogni modifica su `main`), `X.Y.Z` e `X.Y` (release), `sha-<commit>` (ogni build).

### Backup e ripristino

Tutti i dati si trovano in due volumi Docker: `getpaper_pgdata` (PostgreSQL) e `getpaper_uploads` (allegati). Fai il
backup di entrambi, dalla cartella che contiene `docker-compose.yml`:

```bash
# database (formato custom) e allegati
docker compose exec -T postgres pg_dump -U getpaper -Fc getpaper > getpaper-$(date +%F).dump
docker run --rm -v getpaper_uploads:/data:ro -v "$PWD":/backup alpine \
  tar czf /backup/uploads-$(date +%F).tar.gz -C /data .
```

Ripristino (sostituisce i dati attuali):

```bash
docker compose stop app
docker compose exec -T postgres pg_restore -U getpaper -d getpaper --clean --if-exists < getpaper-2026-10-17.dump
docker run --rm -v getpaper_uploads:/data -v "$PWD":/backup alpine \
  tar xzf /backup/uploads-2026-10-17.tar.gz -C /data
docker compose start app
```

Gli amministratori di un workspace possono anche scaricare un **backup GetPaper** del singolo workspace da
**Impostazioni → Esporta** e ripristinarlo su un'altra installazione (vedi [Export](#export)).

## Avvio dai sorgenti

```bash
docker compose up -d --build
```

Apri http://localhost:3000. Il primo accesso propone la creazione del primo account e del primo workspace.

Variabili utili (file `.env` accanto a `docker-compose.yml` oppure in ambiente):

| Variabile | Default | Descrizione |
| --- | --- | --- |
| `URL` | `http://localhost:3000` | URL pubblico, usato nei link di invito e di condivisione |
| `PORT` | `3000` | Porta esposta sull'host |
| `ALLOW_SIGNUP` | `true` | Con `false` ci si registra solo tramite invito (il primo utente può sempre registrarsi), e solo i superadmin e i membri di un workspace possono crearne uno nuovo |
| `IMPORT_MAX_MB` | `500` | Dimensione massima di un archivio ZIP da importare |
| `SUPERADMIN_EMAILS` | | Account sempre superadmin, separati da virgola (vedi sotto) |
| `DEFAULT_LANGUAGE` | `en` | Lingua dell'interfaccia per chi non l'ha scelta: `en`, `it` |
| `DEFAULT_THEME` | `system` | Aspetto per chi non l'ha scelto: `system`, `light`, `dark` |
| `DEFAULT_CONTENT_WIDTH` | `normal` | Larghezza del testo nei documenti, anche nei link pubblici: `normal`, `wide`, `full` |

Ogni utente può sovrascrivere lingua, aspetto e larghezza del testo in **Impostazioni → Profile → Preferenze**.
I valori `DEFAULT_*` valgono anche per le pagine di login e i link pubblici.

I dati stanno nei volumi Docker `pgdata` (PostgreSQL) e `uploads` (allegati).

Comandi più comuni (`make` senza argomenti mostra l'elenco):

| Comando | Cosa fa |
| --- | --- |
| `make start` / `make stop` | Avvia / ferma i container (i dati restano) |
| `make rebuild` | Ricompila l'immagine dai sorgenti e riavvia |
| `make restart` | Riavvia solo l'applicazione |
| `make logs` | Segue il log dell'applicazione |
| `make status` | Stato e salute dei container |
| `make online` | Utenti attivi negli ultimi 15 minuti (`make online MINUTES=60` per una finestra più lunga) |
| `make backup` | Copia del database in `/opt/getpaper-backups` (`make backup-clean` elimina quelle vecchie) |
| `make restore FILE=…` | Ripristina una copia del database (chiede conferma) |
| `make psql` / `make shell` | Console del database / shell nel container |
| `make update` | `git pull` e ricompilazione |

## Funzionalità

- **Workspace multipli**: ogni utente può creare e appartenere a più workspace, completamente isolati
  (membri, ruoli, collezioni, documenti, condivisioni, chiavi API). Selettore in alto a sinistra nella sidebar.
- **Collezioni** con icona e colore, permessi "modifica", "sola lettura" o "privata" con membri espliciti,
  riordino via drag & drop.
- **Documenti annidati** con albero nella sidebar, drag & drop per spostare e riordinare, breadcrumb.
- **Spostamento tra workspace**: da *Sposta* si sceglie anche il workspace di destinazione (tra quelli in cui si può
  scrivere). Il documento passa con sottopagine, cronologia, commenti e allegati; i suoi link pubblici vengono revocati.
- **Editor WYSIWYG** salvato in Markdown: menu `/`, toolbar di formattazione, scorciatoie Markdown, tabelle (maniglie
  per selezionare, inserire, eliminare e trascinare righe e colonne, come in Outline),
  checklist, blocchi di codice con evidenziazione, notice (`:::info`, `:::warning`, `:::tip`, `:::success`),
  testo evidenziato (`==testo==`, come in Outline), immagini e allegati con incolla o trascina (un'immagine selezionata si allinea a sinistra, al centro o a destra
  dal suo menu e si ridimensiona con le maniglie ai lati, agganciandosi alla larghezza delle altre immagini e a
  frazioni della pagina; tenendo premuto Ctrl o Cmd si ridimensiona liberamente). *Modifica in Markdown* nel menu del documento passa al sorgente
  Markdown e ritorno (in sola lettura per chi può solo leggere).
- **Menzioni** con `@`, come in Outline: persone, gruppi, documenti e collezioni (salvate come
  `@[Nome](mention://<id>/<user|document|collection>/<id>)`); documenti e collezioni sono chip che si aprono con
  un clic, anche in modifica. Chi viene menzionato in un documento pubblicato riceve una notifica nella sidebar
  e un'email (disattivabile in Impostazioni → Notifiche), se può leggere il documento.
- Salvataggio automatico, bozze, pubblicazione, cronologia revisioni (ogni versione evidenzia cosa è cambiato
  rispetto alla precedente) con ripristino, preferiti su documenti e collezioni (nell'ordine che scegli), archivio,
  cestino con 30 giorni di conservazione, template, commenti con risposte e risoluzione.
- **Modelli** con variabili e segnaposto, come in Outline: `{date}`, `{time}`, `{datetime}` e `{author}` vengono
  sostituiti quando si crea un documento dal modello; i segnaposto (`!!testo!!`, o il pulsante segnaposto nel menu
  di formattazione di un modello) sono evidenziati nel nuovo documento e si sostituiscono con un clic e scrivendo.
- **Ricerca full-text** in PostgreSQL con evidenziazione dei risultati, filtro per collezione e opzione per includere
  i documenti archiviati.
- **Condivisione pubblica** dei documenti tramite link (`/s/...`), facoltativamente con i documenti annidati,
  l'indicizzazione nei motori di ricerca e la data dell'ultima modifica ([dettagli](#link-pubblici)).
- **Documenti fissati**, come in Outline: gli amministratori fissano documenti in cima alla home, chi può modificare
  una collezione li fissa in cima alla collezione (*Fissa nella home*, *Fissa nella collezione* nel menu del
  documento); le schede si riordinano trascinandole.
- **Backlink**: sotto un documento, *Citato da* elenca i documenti che lo collegano o lo menzionano, tra quelli che
  chi legge può aprire.
- **Membri e ruoli** (admin, editor, viewer), inviti tramite link, chiavi API personali. Gli amministratori del
  workspace possono **sospendere** un membro (non apre il workspace finché non viene riattivato; ruolo, gruppi e
  permessi restano); i superadmin possono sospendere un account ovunque (niente accesso, sessioni chiuse, chiavi API
  disattivate).
- **Condivisione di un documento** con persone o gruppi oltre la sua collezione (*Condividi → Persone con accesso*,
  "può modificare" o "sola lettura"), anche per i documenti annidati, come in Outline; i documenti condivisi
  compaiono in **Condivisi con me**. Lo stesso pannello mostra se ogni persona l'ha già letto (e quando), e sotto
  **Letto da** gli altri membri del workspace che l'hanno aperto, dal più recente.
- **Seguire** documenti e collezioni (*Segui* nel loro menu): una notifica, e un'email se la si vuole, quando un
  documento seguito ha una nuova sessione di modifica, viene pubblicato un documento in una collezione seguita o
  qualcuno condivide un documento con te. Chi pubblica o modifica un documento lo segue automaticamente.
- **Notifiche** anche per i commenti sui documenti seguiti e le risposte nelle tue discussioni, le discussioni
  risolte, l'accesso a una collezione e gli inviti accettati. In **Impostazioni → Notifiche** ognuno sceglie, tipo
  per tipo, quali ricevere anche per email.
- **Webhook**: gli amministratori del workspace inviano gli eventi del workspace ad altri sistemi
  ([dettagli](#webhook)).
- **Commenti su un passaggio**: si seleziona il testo e si sceglie *Commenta*, anche con accesso in sola lettura; il
  passaggio viene evidenziato e la discussione mostra la citazione. Il Markdown del documento non cambia: se il
  passaggio viene cancellato il commento resta, con la citazione barrata.
- **Contenuti incorporati**: un link a YouTube, Vimeo, Loom, Figma, Google Docs/Sheets/Slides/Forms/Drive, Miro,
  Spotify o CodePen incollato su una riga vuota viene mostrato nel documento; nel menu `/` ogni servizio
  (*YouTube*, *Figma*, *Google Sheets*…) o *Incorpora* chiede il link direttamente nel menu, come in Outline; nel Markdown resta un
  link (`[url](url)` su una riga a sé). **Anteprime dei link**: fermando il puntatore su un link a un documento se ne
  vedono titolo e prime righe; le anteprime dei siti esterni sono spente di default (*Impostazioni generali →
  Protezione dei dati*), perché il server scarica la pagina collegata (solo indirizzi pubblici, 5 secondi, 512 KB).
- **Attività e registro di audit**: gli amministratori di un workspace vedono chi è attivo, chi ha modificato quale
  documento, gli accessi e le modifiche a membri, permessi e impostazioni; i superadmin vedono accessi e impostazioni
  dell'installazione ([dettagli](#attività-e-registro-di-audit)).
- **Gruppi**, come in Outline: li creano gli amministratori del workspace, i membri li gestiscono gli amministratori
  del workspace e del gruppo; a un gruppo si può dare accesso in lettura o modifica a una collezione e menzionarlo
  con `@gruppo` avvisa tutti i suoi membri (le menzioni si possono disattivare per gruppo).
- Import ed export Markdown; ogni documento si può scaricare in Markdown, HTML (autonomo, con le immagini
  incorporate), PDF (dalla finestra di stampa del browser) o Word (.docx).
- **Modalità presentazione**, come in Outline: il documento diventa una serie di slide a schermo intero, divise ai
  titoli grandi e medi e ai separatori (frecce, spazio, F per lo schermo intero, Esc per uscire).
- Interfaccia in inglese e italiano, tema chiaro, scuro o automatico.

## Accesso con Microsoft (SSO)

Il login usa Microsoft Entra ID (Azure AD) tramite OpenID Connect, con authorization code flow e PKCE.

1. In Entra ID crea una *App registration* di tipo **Web**, con redirect URI `<URL>/auth/microsoft/callback`,
   ad esempio `https://wiki.example.com/auth/microsoft/callback`.
2. Crea un *client secret* e imposta le variabili nel `.env`:

| Variabile | Descrizione |
| --- | --- |
| `MICROSOFT_CLIENT_ID` | Application (client) ID |
| `MICROSOFT_CLIENT_SECRET` | Client secret |
| `MICROSOFT_TENANT_ID` | Directory (tenant) ID. Con `organizations` accetta account di qualunque organizzazione |
| `MICROSOFT_ALLOWED_DOMAINS` | Facoltativo: solo questi domini email possono entrare (es. `example.com,example.org`) |
| `MICROSOFT_AUTO_PROVISION` | `true` (default): crea l'account al primo accesso. Con `false` entra solo chi è invitato |
| `PASSWORD_LOGIN` | `false` per consentire solo l'accesso Microsoft |
| `MICROSOFT_CALLBACK_PATH` | Percorso del redirect URI: `/auth/microsoft/callback` (predefinito) oppure `/auth/azure.callback`, lo stesso di Outline, per riusare senza modifiche la app registration di un'istanza Outline sullo stesso dominio |

Comportamento:

- Gli account sono legati all'identità Microsoft (tenant e object id). Un account esistente con la stessa email
  viene collegato solo se il tenant è specifico o se i domini sono ristretti.
- Al primo accesso l'utente accetta in automatico gli inviti pendenti per la sua email. Entra inoltre nei
  workspace che elencano il suo dominio in **Impostazioni → Details → Allowed domains**, con il ruolo predefinito.
- Funziona anche dalla pagina di invito ("Join with Microsoft") e riporta l'utente alla pagina richiesta prima
  del login.

## Altri metodi di accesso

Tutti facoltativi e spenti finché non vengono configurati; l'accesso Microsoft e le password funzionano come prima.

**Google, Slack e qualsiasi provider OpenID Connect** (Keycloak, Okta, Authentik, …), con authorization code flow
(e PKCE se il provider lo supporta). Registra presso il provider un'applicazione web con redirect URI
`<URL>/auth/google/callback`, `<URL>/auth/slack/callback` o `<URL>/auth/oidc/callback`:

| Variabile | Descrizione |
| --- | --- |
| `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` | Client OAuth di Google Cloud (tipo *Applicazione web*) |
| `SLACK_CLIENT_ID`, `SLACK_CLIENT_SECRET` | App Slack con *Sign in with Slack* (OpenID Connect) |
| `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` | Qualsiasi provider: gli endpoint vengono letti da `<issuer>/.well-known/openid-configuration` |
| `OIDC_DISPLAY_NAME` | Nome sul pulsante (predefinito `OpenID Connect`) |
| `OIDC_SCOPES` | Predefinito `openid profile email` |
| `<PROVIDER>_ALLOWED_DOMAINS` | Facoltativo: solo questi domini email possono entrare (`GOOGLE_`, `SLACK_`, `OIDC_`) |
| `<PROVIDER>_AUTO_PROVISION` | Crea l'account al primo accesso. Predefinito: il valore di `ALLOW_SIGNUP` |
| `OIDC_TRUST_EMAIL` | `true` per accettare indirizzi che il provider non indica come verificati (`email_verified`) |

Gli account sono legati all'identità presso il provider. Un account esistente con la stessa email viene collegato
solo se il provider indica l'indirizzo come verificato; senza un indirizzo verificato l'accesso viene rifiutato.
Inviti pendenti e domini consentiti dei workspace funzionano come con Microsoft.

**Link via email** (`EMAIL_LOGIN=true`, richiede SMTP): dalla pagina di accesso chi ha un account chiede un link,
valido una sola volta per 15 minuti; al massimo un'email al minuto. La pagina non rivela se un account esiste. Il
link apre una pagina con il pulsante *Accedi*, così i sistemi che controllano i link nelle email non lo consumano.

**Passkey** (`PASSKEYS=true`): ognuno aggiunge le proprie passkey in **Impostazioni → Profilo** (impronta, volto,
PIN del dispositivo o una chiave di sicurezza) e accede con *Accedi con una passkey* senza scrivere l'email.
Funzionano solo sull'indirizzo di `URL`, che deve essere `https` (o `http://localhost`).

Con almeno uno di questi metodi, `PASSWORD_LOGIN=false` disattiva le password come con Microsoft.

## Webhook

In **Impostazioni → Webhook** gli amministratori del workspace aggiungono URL che ricevono gli eventi del
workspace: tutti o alcuni gruppi (`documents`, `collections`, `comments`, `shares`, `users`, `groups`, `invites`,
`api_keys`, `teams`, `data`). Gli eventi sono quelli del registro di audit, più `documents.update` (una nuova
sessione di modifica di un documento pubblicato), `comments.create` e `comments.resolve`; i webhook funzionano anche
con il registro di audit spento.

Ogni evento è una `POST` con un corpo JSON (`id`, `event`, `createdAt`, `workspace`, `actor`, `target`, `data`) e
le intestazioni `X-GetPaper-Event`, `X-GetPaper-Delivery` e `X-GetPaper-Signature: t=<unix time>,s=<firma>`, dove
la firma è l'HMAC-SHA256 esadecimale di `<unix time>.<corpo>` con il segreto del webhook:

```python
import hmac, hashlib
t, s = (p.split("=", 1)[1] for p in header.split(","))
valid = hmac.compare_digest(s, hmac.new(secret.encode(), f"{t}.{body}".encode(), hashlib.sha256).hexdigest())
```

- Fino a 3 tentativi (dopo 10 e 60 secondi), timeout di 10 secondi, redirect non seguiti. Dopo 25 invii falliti di
  seguito il webhook viene disattivato; *Invii* mostra l'ultima settimana.
- Vengono chiamati solo indirizzi pubblici, salvo `WEBHOOKS_ALLOW_PRIVATE=true` (per destinatari nella rete locale).

## Link pubblici

Un documento pubblicato si può rendere visibile fuori dall'autenticazione da **Share → Publish to internet**. Il
link ha la forma `<URL>/s/<token>`, con un token casuale di 24 caratteri (circa 143 bit), quindi non è indovinabile.

- La pagina è in sola lettura, non richiede login e funziona anche con `PASSWORD_LOGIN=false`.
- La pagina è marcata `noindex` e `no-referrer`, così non finisce nei motori di ricerca e non trapela tramite i link in uscita.
- Opzioni nello stesso pannello, come in Outline: **Includi i documenti annidati** (i documenti pubblicati al suo
  interno si leggono dal link, con un albero di lato; i link tra loro restano dentro il link), **Indicizzazione nei
  motori di ricerca** (niente `noindex`, e una sitemap in `<URL>/s/<token>/sitemap.xml`) e **Mostra l'ultima
  modifica** (attiva di default).
- Il pannello mostra quante volte il link è stato aperto e quando l'ultima volta; le aperture dei membri del
  workspace con login non vengono contate. Chi legge è anonimo, quindi non si sa chi l'ha aperto.
- Il link si revoca dallo stesso pannello o da **Impostazioni → Shared Links**.
- La condivisione si può disattivare per l'intero workspace o per una singola collezione.

### Link a una collezione

Un'intera collezione si può condividere con un solo link da **Share** nella pagina della collezione (chi può
modificare la collezione). Il link apre una pagina con il nome e la descrizione della collezione e i suoi documenti,
con l'albero di lato; ogni documento si apre in `<URL>/s/<token>/doc/<id>`, e i link tra loro restano dentro il link.

- Comprende tutti i documenti pubblicati della collezione, anche quelli pubblicati in seguito; bozze, documenti
  archiviati e modelli restano fuori.
- Stesse opzioni dei link ai documenti (chi può aprirlo, indicizzazione nei motori di ricerca con sitemap, ultima
  modifica); si trova e si revoca negli stessi punti.
- Il pannello Share di un documento indica quando il link della sua collezione lo apre, e l'intestazione del
  documento lo mostra come pubblico. Un documento può avere anche un link proprio: i due funzionano in modo
  indipendente.
- Una collezione condivisa ha il mappamondo (l'edificio per l'organizzazione) accanto al nome nella sidebar e un badge
  nella sua pagina.
- Chi legge può cercare nei documenti del link dalla casella sopra l'albero; la ricerca non guarda mai fuori dal link.
  La stessa casella compare nei link a un documento che includono i documenti annidati.

### Link per l'organizzazione

Un link si può far aprire solo alle persone della propria organizzazione, senza renderle membri del workspace
(non vedono collezioni, ricerca o altri documenti). Si impostano i domini in **Impostazioni → Dettagli → Domini
dell'organizzazione** (per esempio `example.com`), poi in **Share** si sceglie *Chi può aprire il link → Persone di
example.com*; con i domini impostati è la scelta predefinita per i nuovi link, e un link esistente si può cambiare
in un senso o nell'altro.

- Chi legge deve fare login. I membri del workspace aprono sempre il link; gli altri devono avere un account con
  un'email di uno dei domini, verificata da un accesso: Microsoft (con un tenant specifico o
  `MICROSOFT_ALLOWED_DOMAINS`), Google, Slack, OpenID Connect o un link di accesso via email. Password e passkey non
  dimostrano l'indirizzo, quindi gli account che hanno usato solo quelli vengono rifiutati.
- Gli account si creano al primo accesso quando `MICROSOFT_AUTO_PROVISION` / `<PROVIDER>_AUTO_PROVISION` lo
  consentono; chi non appartiene a nessun workspace arriva direttamente al documento richiesto. Con
  `ALLOW_SIGNUP=false` non può nemmeno creare un workspace suo: dopo il login può solo aprire i link condivisi con lui.
- Il pannello elenca chi l'ha aperto da fuori del workspace (e quando); le pagine non vengono mai indicizzate.
- Valgono le stesse regole dei link pubblici: non funziona se i link pubblici sono disattivati per l'installazione,
  il workspace o la collezione.

## Import

Da **Impostazioni → Import** (o dal menu `…` di una collezione → *Import…*) si carica un file `.md`, `.txt`,
`.html` oppure un archivio `.zip` (o `.tar.gz`) che li contiene. Vanno bene gli export Markdown di Outline, Notion,
Obsidian, GitBook e BookStack; Confluence e Wiki.js hanno un importer dedicato (sotto).

- Le cartelle di primo livello diventano collezioni. Se si sceglie una collezione di destinazione, diventano
  documenti al suo interno.
- Le sottocartelle diventano documenti annidati. `Pagina.md` e la cartella `Pagina/` vengono uniti.
  `index.md` o `README.md` dentro una cartella diventa il contenuto della cartella stessa.
- Il titolo viene preso dal front matter `title:`, dal primo `# Titolo` o dal nome del file. I suffissi esadecimali
  di Notion vengono rimossi.
- Immagini e altri file diventano allegati. I link relativi tra documenti, i link agli allegati e i
  `[[wiki link]]` di Obsidian vengono riscritti. I link ai documenti importati diventano menzioni (l'etichetta con
  l'icona, come quando si scrive `@`) con il testo del link; i link con un'ancora, un titolo o testo formattato
  restano link.
- Una cartella contenitore unica (es. `export/…`) viene ignorata automaticamente.
- I file HTML vengono convertiti in Markdown.

### Confluence

Si importa l'export **XML** o **HTML** di uno spazio (Cloud: *Impostazioni spazio → Esporta spazio*;
Server/Data Center: *Space tools → Content Tools → Export*). Lo ZIP si carica così com'è; l'importer
riconosce il formato automaticamente.

- **XML** (consigliato, contiene `entities.xml`): vengono importate solo le pagine correnti (non bozze, cestino e
  versioni storiche), con gerarchia, ordine e **date di creazione e modifica** originali. Le menzioni diventano
  `@nome` (dall'account Confluence). `entities.xml` non è soggetto al limite `MAX_UPLOAD_MB` dei singoli file.
- **HTML**: più spazi si possono importare insieme mettendo le cartelle nello stesso ZIP.

- Ogni spazio diventa una collezione (con una collezione di destinazione, le pagine finiscono al suo interno).
- La gerarchia viene ricostruita dai breadcrumb di ogni pagina, l'ordine dall'albero delle pagine in `index.html`.
- Link tra pagine, immagini e allegati vengono riscritti. Gli allegati elencati nella sezione *Attachments* ma non
  mostrati nel testo vengono aggiunti in fondo alla pagina. Icone e fogli di stile dell'export vengono scartati.
- Macro convertite: pannelli info/note/warning/tip → notice, blocchi di codice (con linguaggio), expand, liste di
  attività, tabelle, stati, emoticon, menzioni (come testo). Indice (TOC) e macro dinamiche vengono omessi.
- Link a pagine di altri spazi (non presenti nell'export) restano come testo.
- Non vengono importati: autori (le pagine risultano create da chi importa), commenti, cronologia delle versioni,
  etichette e permessi. L'export PDF non è supportato.

### Wiki.js

I contenuti di Wiki.js 2 vengono riconosciuti in due forme, come ZIP o tar.gz:

- l'**export** da *Administration → Utilities → Export* (scegliendo almeno *Pages* e *Assets*; Wiki.js scrive
  `pages.json.gz` e una cartella `assets/` in una cartella del suo server). `pages.json.gz` non è soggetto al limite
  `MAX_UPLOAD_MB` dei singoli file;
- i file dello storage **Local File System** o **Git** (pagine `.md` e `.html` con il loro front matter), anche i
  backup su disco `wiki-*.tar.gz` così come sono.

- Le cartelle di primo livello diventano collezioni e i percorsi annidati documenti annidati. Una pagina di primo
  livello con lo stesso percorso di una cartella (`guida` e `guida/…`) dà il suo titolo alla collezione e ne diventa
  il primo documento.
- Le date di creazione e modifica vengono conservate; le pagine non pubblicate diventano bozze di chi importa.
- Le pagine in una lingua diversa da quella principale finiscono in una cartella con il nome della lingua (`fr/…`),
  come nello storage di Wiki.js.
- I link tra le pagine (anche con la lingua, `/en/…`, e con le ancore) e agli asset vengono riscritti; immagini e
  altri asset diventano allegati. I link alle pagine diventano menzioni, come in ogni import; i link a pagine che
  non sono nell'archivio diventano testo semplice.
- I diagrammi (draw.io, salvati da Wiki.js come SVG in base64 nella pagina) e le immagini incorporate nel testo come
  URI `data:` diventano allegati accanto alla pagina. Le schermate di terminale scritte in HTML (un `<pre>` con
  testo colorato, come le schermate 5250 di IBM i) diventano immagini SVG uguali all'originale.
- Wiki.js 2 scrive `pages.json.gz` leggendo le pagine a blocchi senza un ordine: le pagine esportate due volte
  vengono importate una volta sola, le virgole mancanti che questo lascia nel file sono tollerate, ma le pagine che ha
  saltato non si possono recuperare. Se mancano pagine, importa i file dello storage.
- Le citazioni marcate `{.is-info}`, `{.is-success}`, `{.is-warning}` o `{.is-danger}` (anche dall'editor visuale)
  diventano notice; le dimensioni delle immagini (`=300x`) e gli attributi `{.classe}` vengono rimossi. Le pagine
  HTML vengono convertite in Markdown; le pagine AsciiDoc vengono importate dall'export come l'HTML generato da
  Wiki.js (dai file dello storage vengono saltate).
- Non vengono importati: utenti e autori, commenti, cronologia delle pagine, tag, navigazione e descrizioni.

Nel campo **Origine** si sceglie lo strumento di provenienza (Confluence, Wiki.js, Outline, Notion, Obsidian, Markdown) per
vedere le istruzioni di esportazione; con *Rilevamento automatico* (predefinito) il formato viene riconosciuto dal
contenuto dello ZIP. Se l'origine scelta non corrisponde all'archivio, l'import viene rifiutato con un messaggio chiaro.
Il risultato indica il formato riconosciuto.

API: `POST /api/collections.import` (multipart: `file`, `source` opzionale tra `auto`, `confluence`, `wikijs`,
`outline`, `notion`, `obsidian`, `markdown`, `collectionId` opzionale, `publish`). La risposta contiene `format`
(`confluence-xml`, `confluence-html`, `wikijs-export`, `wikijs-storage` o `markdown`).

## Email di invito

Con un server SMTP configurato, gli inviti vengono spediti per email: un messaggio nella lingua di chi invita, con
workspace, ruolo e il pulsante *Accetta l'invito* (con l'accesso Microsoft attivo indica di entrare con l'account
aziendale). Chi ha già un account viene aggiunto subito al workspace (la finestra di invito lo segnala) e riceve un avviso il
cui link apre quel workspace.

- In **Impostazioni → Membri → Invita** la casella *Invia l'invito per email* (attiva di default).
- Negli inviti in sospeso: *Invia email* / *Invia di nuovo*, la data dell'ultimo invio e *Invia email a tutti gli inviti
  in attesa*.
- In **Impostazioni generali → Email** (superadmin): *Verifica connessione* e *Invia un'email di prova* a sé stessi.

| Variabile | Descrizione |
| --- | --- |
| `SMTP_HOST`, `SMTP_PORT` | Server di posta (senza `SMTP_HOST` le email sono disattivate) |
| `SMTP_USERNAME`, `SMTP_PASSWORD` | Credenziali (per SendGrid: `apikey` e la chiave API) |
| `SMTP_FROM_EMAIL`, `SMTP_FROM_NAME` | Mittente; senza `SMTP_FROM_NAME` il nome del mittente è il nome del prodotto |
| `SMTP_SECURE` | `ssl` (porta 465), `starttls` (587) o `none`; se vuoto si deduce dalla porta |

## Superadmin e impostazioni generali

Il **superadmin** gestisce le impostazioni comuni a tutti i workspace dell'installazione, in
**Impostazioni → Impostazioni generali** (la voce compare solo ai superadmin):

- **Aspetto del marchio**: nome del prodotto (se vuoto resta *GetPaper*; è mostrato nella scheda del browser, nella
  pagina di accesso, accanto al logo, nei link pubblici, nelle email e nel documento di benvenuto dei nuovi workspace;
  file di backup e server MCP mantengono il nome tecnico GetPaper), colore dell'header (la barra in alto; il colore del testo è scelto in automatico per il
  contrasto) e colore di accento (pulsanti, link). Valgono anche nelle pagine di accesso e nei link pubblici.
  **Colore dell'header dei link pubblici** colora la barra in alto delle pagine aperte con un link pubblico (testo e
  logo in bianco o nero per il contrasto).
- **Protezione dei dati**: abilita o disabilita i backup dei workspace, l'export Markdown (vault Obsidian e download
  dei singoli documenti) e i link pubblici. Il blocco è applicato dal server; disattivando i link pubblici quelli
  esistenti smettono di funzionare finché non vengono riattivati.
- **Valori predefiniti per gli utenti**: lingua, aspetto e larghezza dei documenti. Hanno la precedenza sulle
  variabili `DEFAULT_*`, che restano il valore di partenza.
- **Attività e registro di audit**: per quanti giorni conservare il registro e se gli amministratori dei workspace
  vedono i documenti letti da ogni persona (vedi [Attività e registro di audit](#attività-e-registro-di-audit)).
- **Superadmin**: elenco, aggiunta per email (l'account deve esistere) e rimozione (ne resta sempre almeno uno).

Il primo account creato è superadmin. I superadmin hanno il badge *Superadmin* nell'elenco **Membri** e sono elencati
in **Impostazioni generali → Superadmin**. Con `SUPERADMIN_EMAILS` (separati da virgola) si possono indicare account che
sono sempre superadmin, ad esempio per recuperare l'accesso. Essere superadmin non dà accesso ai workspace di cui non
si è membri.

## Attività e registro di audit

Gli amministratori di un workspace trovano **Impostazioni → Attività**, con tre schede e un filtro sul periodo:

- **Persone**: per ogni membro il ruolo, l'ultima attività, l'ultimo accesso, il numero di accessi, i documenti
  pubblicati e modificati nel periodo. Cliccando una persona si vedono le sue modifiche. Il numero di documenti letti
  da ogni persona compare solo se un superadmin lo attiva (*Impostazioni generali → Documenti letti da ogni
  persona*, disattivato di default).
- **Modifiche ai documenti**: chi ha modificato quale documento pubblicato e quando, dalla cronologia delle revisioni
  (i salvataggi della stessa persona entro 5 minuti contano come una modifica), con filtro per persona e collezione.
- **Registro di audit**: accessi riusciti e non riusciti dei membri, inviti, ruoli, rimozioni, gruppi, collezioni e
  loro permessi, documenti pubblicati, spostati, archiviati, ripristinati o eliminati, link pubblici, chiavi API,
  import, export e impostazioni del workspace, con indirizzo IP, browser e canale (web, chiave API, MCP). Filtri per
  tipo, persona e testo, ed **export CSV** (fino a 20 000 eventi).

I superadmin trovano **Impostazioni → Registro di audit** dell'installazione: accessi riusciti e non riusciti (anche
con email sconosciuta), nuovi account, impostazioni generali, superadmin, workspace creati ed eliminati. Come nel
resto dell'applicazione, i superadmin non vedono cosa succede nei workspace di cui non sono amministratori.

- Le bozze sono private: non vengono registrate finché non sono pubblicate.
- Il registro viene conservato per 90 giorni di default; i superadmin lo cambiano in *Impostazioni generali →
  Attività e registro di audit* (da 1 a 3650 giorni; 0 spegne il registro ed elimina ciò che è stato registrato).
  Anche lo spegnimento viene registrato.
- L'indirizzo è l'ultimo valore di `X-Forwarded-For` (quello aggiunto dal reverse proxy), altrimenti `X-Real-IP`,
  altrimenti l'indirizzo della connessione: esegui GetPaper dietro un reverse proxy, altrimenti i client possono
  inviare un `X-Forwarded-For` qualsiasi.
- Nulla di tutto questo è disponibile con le chiavi API. La registrazione dell'attività dei dipendenti può essere
  soggetta a norme sul lavoro e sulla privacy (in Italia l'art. 4 dello Statuto dei Lavoratori e il GDPR):
  verificale prima di scegliere cosa attivare e per quanto tempo.

## Export

Da **Impostazioni → Esporta**:

- **Backup per GetPaper** (solo amministratori): ZIP con `getpaper-backup.json` e la cartella `attachments/`.
  Contiene collezioni (icona, colore, permessi, membri delle collezioni private), documenti con gerarchia, bozze,
  modelli e archiviati, date, cronologia delle revisioni, commenti e allegati. Si ripristina in un'altra istanza da
  **Impostazioni → Import** (origine *Backup GetPaper* o rilevamento automatico) nel workspace corrente:
  - gli autori vengono abbinati per email ai membri del workspace di destinazione; il resto viene attribuito a chi
    ripristina;
  - id e link restano gli stessi se liberi; se sono già usati (es. ripristino nella stessa istanza) vengono rigenerati
    e i link interni riscritti;
  - non sono inclusi: utenti e ruoli, impostazioni del workspace, link pubblici, preferiti, chiavi API.
- **Vault Obsidian**: i documenti pubblicati leggibili dall'utente come file Markdown. Una cartella per collezione,
  documenti annidati come `Pagina.md` + `Pagina/`, link interni come `[[wiki link]]`, allegati in `_attachments/`,
  notice come callout (`> [!info]`), date e titolo originale nel front matter. Reimportando il vault (origine
  *Obsidian*) callout e titoli vengono riconvertiti.

API: `POST /api/workspace.export` con `{"format": "backup" | "obsidian"}`, risponde con lo ZIP.

## Server MCP (per LLM)

Il backend espone un server [MCP](https://modelcontextprotocol.io) su `POST /mcp` (trasporto Streamable HTTP).
L'autenticazione usa una chiave API personale, creata da **Impostazioni → API Keys & MCP**. Alla creazione si sceglie:

- **Accesso**: *sola lettura* (l'LLM cerca e legge) oppure *lettura e scrittura*;
- **Workspace**: solo quello corrente, alcuni, oppure tutti quelli dell'utente (anche futuri);
- **Collezioni**: tutte oppure solo alcune (in quel caso l'LLM non vede altro, nemmeno le bozze senza collezione,
  e non può creare collezioni);
- **Scadenza**: nessuna, 30, 90, 180 giorni o 1 anno.

Il permesso effettivo non supera mai quello dell'utente; con una chiave non si possono amministrare i workspace
(membri, impostazioni), modificare le impostazioni generali né creare altre chiavi. Una chiave scaduta viene rifiutata.

Una chiave valida in più workspace richiede una sola configurazione nel client: lo strumento `list_workspaces` elenca i
workspace della chiave, ogni strumento accetta il parametro facoltativo `workspace` (nome o id; senza, si usa il
workspace predefinito della chiave) e `search_documents` cerca in tutti con `all_workspaces: true`. I documenti
archiviati sono esclusi da `search_documents`, a meno di `include_archived: true` (`includeArchived` in
`documents.search`). Nelle API REST il
workspace si sceglie con l'intestazione `X-Workspace: <id>`.

```bash
claude mcp add --scope user --transport http getpaper http://localhost:3000/mcp \
  --header "Authorization: Bearer ol_api_..."
```

Per altri client (Claude Desktop, Cursor, …):

```json
{ "mcpServers": { "getpaper": { "type": "http", "url": "http://localhost:3000/mcp",
  "headers": { "Authorization": "Bearer ol_api_..." } } } }
```

Strumenti disponibili:

| Area | Strumenti |
| --- | --- |
| Workspace | `list_workspaces`, `workspace_info` |
| Collezioni | `list_collections`, `get_collection_tree`, `create_collection`, `update_collection` |
| Lettura | `search_documents`, `list_documents`, `list_drafts`, `list_templates`, `get_document`, `list_revisions` |
| Scrittura | `create_document`, `update_document` (anche `append_text`), `move_document`, `archive_document`, `delete_document`, `restore_document` |
| Collaborazione | `list_comments`, `add_comment`, `share_document`, `unshare_document` |

I documenti si indicano per id, urlId o URL completo. Le collezioni si indicano per id, urlId o nome.

## API

API RPC in stile Outline: `POST /api/<metodo>` con corpo JSON, risposta `{ "ok": true, "data": ... }`.
Autenticazione tramite cookie di sessione o `Authorization: Bearer <chiave API>`.

```bash
curl -X POST http://localhost:3000/api/documents.search \
  -H "Authorization: Bearer ol_api_..." -H "Content-Type: application/json" \
  -d '{"query":"onboarding"}'
```

Metodi principali: `auth.*`, `teams.*` (workspace), `users.*`, `invites.*`, `collections.*`, `documents.*`,
`revisions.*`, `stars.*`, `shares.*`, `comments.*`, `attachments.create`, `apiKeys.*`.
L'elenco completo è in `server/src/api/mod.rs`.

## Struttura

```
server/   backend Rust (axum + sqlx + PostgreSQL), migrazioni in server/migrations
web/      frontend React + TipTap (ProseMirror), compilato con Vite e servito dal backend
```

Sviluppo frontend con hot reload: avvia lo stack, poi `cd web && npm install && npm run dev`
(il proxy di Vite inoltra `/api` e `/files` a `localhost:3000`).

## Differenze rispetto a Outline

- Niente collaborazione in tempo reale (Y.js). Il salvataggio è automatico; se un altro utente ha modificato
  il documento nel frattempo, compare un avviso di conflitto con il pulsante per ricaricare.
- Accesso con email e password, Microsoft Entra ID, Google, Slack, un provider OpenID Connect generico, un link via
  email o passkey. Nessun'altra integrazione oltre ai webhook.

## Contribuire

Segnalazioni, idee e pull request sono benvenute: vedi [CONTRIBUTING.md](CONTRIBUTING.md) (in inglese). I problemi di
sicurezza vanno segnalati in privato come descritto in [SECURITY.md](SECURITY.md). Le modifiche tra una release e
l'altra sono elencate in [CHANGELOG.md](CHANGELOG.md).

## Licenza

GetPaper è distribuito con licenza [MIT](LICENSE).
