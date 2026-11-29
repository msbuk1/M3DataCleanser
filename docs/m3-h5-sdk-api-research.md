# M3 H5 SDK / Odin: API and authentication research

> **Historical research note.** It informed the ION API prototype and remains a useful protocol reference. Release 1 now uses a backend-service `.ionapi` and Rust `reqwest` for ION API calls; the Python sidecar handles file reading, pandas recipes, and Excel writing only. The Python-transport recommendation below is superseded. See `BUILD_PLAN.md` Slice 6.

**Date:** 2026-11-28  
**Repository:** <https://github.com/infor-cloud/m3-h5-sdk>  
**Pinned source:** `master` at `6a89ffca1397e13850900405091df82bc76aad2b` (2026-10-16, merge of PR #233). The published `@infor-up/m3-odin` and `@infor-up/m3-odin-cli` 8.2.0 npm metadata both report the same `gitHead`. ([repository metadata][repo-api], [core npm metadata][npm-core], [CLI npm metadata][npm-cli])

## Executive answer

**Verified:** this repository is **Odin, a TypeScript/RxJS/Angular SDK and development CLI for M3 web applications**, not a Python client, general-purpose REST/ODate client, API catalog, credential-provisioning service, or bulk-export product. Its core value here is that it shows the concrete M3 MI HTTP protocol, response shapes, CSRF behavior, H5 session behavior, and ION API authentication patterns that a separate adapter can implement. ([README.md:3-9][readme-purpose], [core package.json:2-20][pkg-core])

**Verified:** it can help with the *authorization setup process*: the linked first-party repository guidance says an authorized user can create an app under **InforOS Portal → ION API → Authorized Apps**, then download an `.ionapi` configuration file. The SDK consumes that file; it does not create the app registration or grant M3 permissions. ([issue #55 collaborator guidance][issue55], [CLI login source:59-85,190-193][cli-auth-config])

**Verified:** the primary data path is M3 MI transactions over HTTP GET, currently defaulting to `/m3api-rest/v2/execute/{program}/{transaction}`. It is not a generic public REST/ODate client. The caller must already know the MI program, transaction, input fields, and output fields. ([MI runtime:474-576][mi-execute])

**Historical recommendation:** use the SDK as a **protocol reference**, not as a runtime dependency of the Tauri/Python application. At the time, the proposed path was a narrow Python transport operation that authenticates, calls documented MI list/get transactions, preserves raw string values and metadata, and writes the canonical Parquet contract with `src_row`. That Python-transport recommendation is superseded by the current backend-service + Rust `reqwest` direction in `BUILD_PLAN.md`; the protocol findings remain useful. ([current adapter:30-53][local-adapter])

**Unknown:** whether the target M3 environment supports v2, which MI transactions expose the required tables, the production ION API route and non-interactive auth options, and the transactions' real pagination/export limits. Those require the M3 administrator and current official M3/ION API documentation; they are not established by this repository.

---

## 1. What the SDK is and is not

### Verified

| Area | Finding | Evidence |
|---|---|---|
| Product | Odin is a framework for M3 web applications. It has a CLI, a core API with only RxJS as a peer dependency, and Angular services. | [README.md:3-9][readme-purpose], [core package.json:15-20][pkg-core] |
| UI scope | It is explicitly **not** a UI-component framework, although Infor IDS/SoHo controls are optional. | [README.md:9][readme-purpose] |
| Data operations | `MIService.execute` calls MI programs/transactions to get, list, or change M3 data. The same generic GET mechanism is used for reads and writes; the transaction name determines the operation. | [README.md:268-283][readme-mi], [MI types:131-154][mi-request-types] |
| H5 integration | Services can retrieve M3 user context and execute bookmarks/searches. H5 session reuse and program launching are specifically tied to running in an H5 tab. | [README.md:5-7][readme-purpose], [M3 runtime:291-368][m3-h5-host], [M3 runtime:543-565][m3-launch], [M3 types:302-313][m3-application-types] |
| ION API | A generic `IonApiService` can call caller-supplied ION API URLs with a bearer token. `MIServiceCore` itself has `isIonApi = false` with a `TODO not implemented yet`; routing MI through ION API is supplied by the **development proxy**, not by an integrated MI-to-ION transport in the core service. | [ION source:73-189][ion-core], [MI runtime:327-336][mi-ion-todo], [MI runtime:460-465][mi-ion-execute-http], [CLI proxy:96-139][cli-proxy] |
| Packaging | Current core and Angular packages are 8.2.0; Angular peers are Angular 18.2.4 and RxJS 7.8. The CLI requires Node >=18.19.0. | [core package.json:2-20][pkg-core], [Angular package.json:2-23][pkg-angular], [CLI package.json:2-35][pkg-cli] |
| Not an API catalog | The public surface exports HTTP, MI, form, M3 user/application, and ION services. There is no OpenAPI/Swagger import, endpoint enumeration, or MI-program discovery service in the inspected public API. `MRS001MI/LstAdtFieldInf` provides field metadata only for a program/transaction already supplied by the caller. | [public-api.ts:1-8][public-api], [MI runtime:694-723][mi-metadata-call] |
| Not credential provisioning | CLI login reads an existing `.ionapi` file and configured M3/Portal URLs. The portal step that creates/downloads the registration is external to the SDK. | [CLI login:90-119][cli-login], [CLI config reader:190-193][cli-read-config], [issue #55][issue55] |
| Not a bulk exporter | No M3 data-export/file-download API was found in the public service surface. The MI service returns JSON records; the form service returns parsed XML panels. The default XHR implementation reads `responseText` and ignores the requested `responseType`. | [public-api.ts:1-8][public-api], [MI runtime:779-919][mi-response-parsers], [form parser:102-141][form-parser], [HTTP implementation:22-105][http-xhr] |
| Documentation freshness | The repository's hosted TypeDoc page identifies itself as **v8.0.0**, while current source and npm metadata are 8.2.0. Current source/changelog should therefore take precedence for behavior. | [hosted TypeDoc index][typedoc], [CHANGELOG.md:64-90][changelog-8], [npm core metadata][npm-core] |

### Practical interpretation

The SDK is best described as **an M3 UI/application integration SDK that contains a small MI REST client and development authentication tooling**. It is not evidence that Infor offers a general public REST API for arbitrary M3 tables. The MI endpoint is real and concrete, but the business API contract remains specific to each MI program/transaction and the customer's M3 configuration.

---

## 2. Authentication and session flows

### 2.1 H5-hosted web application

**Verified flow:**

1. When running in an iframe, `UserServiceCore` assumes it may be hosted in H5, registers a `message` listener, and sends `{ "m3Command": "user" }` to `parent` using `postMessage`. H5 replies with `m3User`, `principalUser`, and `userContext`. ([M3 runtime:291-368][m3-h5-host])
2. If H5 does not answer within 500 ms, the service falls back to `MNS150MI/GetUserData`. ([M3 runtime:310-320,395-417][m3-user-load])
3. The resulting current company/division are pushed into `MIServiceCore`, which adds `;cono=...;divi=...` to later MI URLs unless overridden. ([M3 runtime:476-491][m3-user-context], [MI runtime:484-544][mi-company-division])
4. H5 program launch is also `parent.postMessage`, and the interface documentation says it has no effect outside H5. ([M3 runtime:543-565][m3-launch], [M3 types:302-313][m3-application-types])

**Implication:** an installed Tauri application is not an H5 iframe and cannot rely on this session-reuse mechanism. It needs its own supported M3/ION authentication path.

### 2.2 Direct M3 access in local development

**Verified:**

- The README says on-premise M3 usually has basic authentication enabled and does not need `odin login`. It does not document a username/password credential store in the core SDK. ([README.md:126-136][readme-auth])
- For cloud development, `odin login` can open a browser, obtain an ION API bearer token, optionally visit `{m3Url}/mne` to obtain M3 cookies, and update `odin.json`. ([README.md:138-148][readme-auth], [CLI login:90-127][cli-login])
- The CLI waits for a cookie named `JSESSIONID` whose path is `/mne`, then writes the browser's cookies to a temporary `cookieheader.json`. ([CLI login:201-225][cli-cookie-wait])
- In multi-tenant proxy mode without `--ion-api`, the proxy injects those cookies into `/m3api-rest`, `/mne`, and `/ca` requests. ([CLI proxy:96-139][cli-proxy], [multi-tenant authenticator:46-64][mtauth-cookies])
- Direct MI calls also perform `GET /m3api-rest/csrf` and send the returned raw token as `fnd-csrf-token`. ([MI runtime:343-505][mi-csrf])

**Unknown:** whether the target on-premise/cloud M3 permits basic auth, the exact service-account/session policy, and whether an external installed app may reuse an H5 `JSESSIONID`. The repository does not establish production policy for those questions.

### 2.3 ION API bearer-token flow

**Verified CLI flow:**

1. The `.ionapi` JSON contains abbreviated fields including `ti` (tenant), `ci` (client ID), `cs` (client secret), `iu` (ION API host), `pu` (auth-provider URL), `oa` (authorization path), and `ru` (redirect URI). ([CLI auth models:4-42][cli-auth-models])
2. The CLI constructs `pu + oa` with query parameters `client_id`, `redirect_uri`, and `response_type=token`, then launches a headed Puppeteer browser. This is an OAuth 2.0 implicit-style browser flow, not a client-credentials exchange. The declared `cs` field is not used by this authorization URL construction. ([CLI auth models:44-69][cli-auth-models], [CLI login:90-106][cli-login])
3. It waits for a redirect to `ru`, reads `access_token`, `token_type`, and `expires_in` from the URL fragment, and writes `Authorization: <token_type> <access_token>` to temporary `authorizationheader.json`. ([CLI login:161-180][cli-token-capture])
4. `odin serve --multi-tenant --ion-api` adds the bearer token and rewrites `/m3api-rest` to `/M3/m3api-rest` on the configured ION API target. The proxy also rewrites `/ca` to `/IDM`. ([CLI proxy:96-139][cli-proxy], [CLI login config update:130-148][cli-config-update])
5. For that ION-routed MI path, the proxy returns a fake CSRF token for `/m3api-rest/csrf` and removes `fnd-csrf-token` from the upstream request, with the source comment that M3 does not appear to accept/use that token through ION API. This is a **development-proxy workaround**, not a general production API guarantee. ([multi-tenant authenticator:66-79][mtauth-csrf], [CHANGELOG.md:293-294][changelog-proxy-csrf])

**Verified runtime ION flow:**

- `IonApiServiceCore` obtains a token with same-origin `GET /grid/rest/security/sessions/oauth?rid=...`; forced refresh adds `forceRefresh=true&`. The response body is used directly as the token string. ([ION source:191-243][ion-token-load])
- If no ION base URL was set, it asks `FormService.getEnvironmentContext()` for `ionApiUrl`. ([ION source:213-238][ion-token-load])
- Subsequent ION calls receive `Authorization: Bearer <token>`, `x-infor-ionapi-platform: m3-odin`, and `x-infor-ionapi-source: m3-odin-<source>`. A 401 triggers one token refresh and one retry unless disabled. ([ION source:124-189][ion-execute], [ION retry policy:245-247][ion-retry], [ION constants:45-62][ion-headers])
- The development-only `setDevelopmentToken` is restricted to hostname `localhost` and uses `/ODIN_DEV_TENANT` as a relative base. ([ION source:85-96][ion-dev-token])

**Important distinction:** `/grid/rest/security/sessions/oauth` is used as a same-origin H5/grid session endpoint by the SDK. The repository does **not** establish that an external Python process should call that URL directly. The `.ionapi` browser flow is the evidenced external-development path.

### 2.4 Portal-assisted cloud login

`odin login-cloud` opens `{portalUrl}/{tenant}`, waits for the portal UI, then visits `{m3Url}/mne` and captures the M3 session cookie. It does not itself capture an ION API access token. ([CLI login-cloud:10-41][cli-login-cloud], [CHANGELOG.md:92-105][changelog-login-cloud])

### 2.5 Security limitations of the development tooling

**Verified limitations:**

- Bearer tokens and cookies are written as plaintext files in the OS temporary directory. The proxy logs the cookie and authorization header values. ([CLI login:173-187][cli-token-storage], [multi-tenant authenticator:46-101][mtauth-secrets])
- The current CLI comments out persistence of `expirationTimestamp`, although the proxy reads that property. The CLI is therefore not a complete production token-refresh/credential-vault implementation. ([CLI login:173-180][cli-token-storage], [multi-tenant authenticator:80-95][mtauth-token-expiry])

**Recommendation:** do not copy these storage/logging patterns into M3 Data Cleanser. Use a supported production auth flow, Windows credential protection where appropriate, in-memory session state, TLS verification, secret redaction, and explicit expiry/re-authentication behavior.

---

## 3. Concrete API calls and request/response shapes

The shapes below are reconstructed from the implementation and unit-test fixtures. **No live M3 environment was available, so they are source-evidenced shapes, not captured production responses.**

### 3.1 M3 MI transaction — v2 default

**Request**

```http
GET /m3api-rest/v2/execute/{program}/{transaction}
    ;metadata={true|false}
    ;maxrecs={number}
    ;excludempty={true|false}
    [;cono={company}]
    [;divi={division}]
    [;returncols={comma-separated fields}]
    ?{inputField}={encodedValue}&...&_rid={random}
Accept: application/json
Content-Type: application/json; charset=UTF-8
fnd-csrf-token: {token}        # when CSRF is enabled and available
```

**Verified details:**

- v2 is the default. v1 is selected with `version: 1`. ([MI runtime:327-341][mi-version], [MI runtime:474-480][mi-default-version])
- Defaults are `metadata=false`, `maxrecs=100`, and `excludempty=false`. The SDK's option documentation says `maxReturnedRecords=0` means all rows; this is an SDK comment, not independently verified backend behavior. ([MI runtime:511-522][mi-url-build], [MI types:51-61][mi-options])
- `company`/`division` override the user context. Otherwise current company/division from `UserService` are used. ([MI runtime:524-544][mi-company-division])
- `outputFields` becomes `;returncols=...`. Input record fields become query parameters using `encodeURIComponent`; null fields are omitted. A random `_rid` is always appended. ([MI runtime:546-576][mi-url-build])
- The request is GET even for change transactions; write semantics belong to the named MI transaction. ([MI runtime:361-371][mi-http-request], [MI runtime:583-624][mi-transaction-requests])
- The v2 URL still contains `;metadata=...`, but the source comment says the v2 endpoint does not currently support that flag. Metadata is fetched separately when requested. ([MI runtime:515-520][mi-url-build])

**Success shape used by the parser/tests**

```json
{
  "results": [
    {
      "records": [
        { "USID": "ADMIN", "CONO": "100" }
      ]
    }
  ],
  "nrOfFailedTransactions": 0,
  "wasTerminated": false
}
```

The parser reads only `results[0].records`, turns each record into an `MIRecord`, and exposes the first record as `item` plus all records as `items`. Values are right-trimmed and remain strings unless `typedOutput` is enabled. ([MI runtime:842-919][mi-v2-response], [MI tests:143-157][mi-tests-v2])

**Error shapes used by the parser/tests**

```json
{
  "results": [
    {
      "errorMessage": "User does not exist",
      "errorType": "ServerReturnedNOK",
      "errorCode": "WUS0503",
      "errorField": "USID",
      "records": []
    }
  ],
  "nrOfFailedTransactions": 1,
  "wasTerminated": false
}
```

HTTP 400 error bodies may instead carry those fields at the top level. `hasErrors` checks `wasTerminated` or `nrOfFailedTransactions > 0`; error fields may also include `terminationErrorType` and `terminationReason`. In 8.1.0+ an MI response with `hasError()` is delivered on the RxJS error channel. ([MI runtime:648-690,750-774][mi-v2-errors], [MI runtime:894-898][mi-has-errors], [MI tests:159-219][mi-tests-v2-errors], [CHANGELOG.md:15-62][changelog-errors])

### 3.2 M3 MI transaction — v1 compatibility path

```http
GET /m3api-rest/execute/{program}/{transaction};metadata=true;maxrecs=100;excludempty=false?...&_rid=...
```

The v1 parser expects `MIRecord[]`, each containing `NameValue: [{ Name, Value }]`. Optional metadata is under `Metadata.Field`, with `@name`, `@length`, `@type`, and `@description`. Errors may be under `ErrorMessage` or at the top level with `@code`, `@field`, `@type`, and `Message`. ([MI runtime:729-748,783-837][mi-v1-response], [MI runtime:960-985][mi-v1-metadata], [MI tests:108-140][mi-tests-v1], [MI tests:466-497][mi-tests-v1-metadata]) The v1 metadata parser also requires `Field.length > 1`, so a single-field metadata array returns `null`.

The changelog says v1 remains temporarily for compatibility and should be verified carefully; v2 became the default in 8.0.0. ([CHANGELOG.md:64-84][changelog-8])

### 3.3 CSRF token

```http
GET /m3api-rest/csrf
```

**Verified behavior:**

- The raw response body becomes the token; MI requests send it as `fnd-csrf-token`. ([MI runtime:409-455,588-624][mi-csrf])
- The SDK caches it for 30 seconds, de-duplicates concurrent token fetches, and retries the token GET up to twice for network/5xx/timeout failures. It does not retry 4xx; a 404 disables CSRF for later calls and proceeds without the header. ([MI runtime:323-457][mi-csrf-resilience], [CHANGELOG.md:5-13][changelog-csrf])
- Business MI transactions themselves are not retried by this logic. ([MI runtime:386-389][mi-csrf-resilience])

**Recommendation for Python:** treat 30 seconds as the SDK's caching policy, not proof of the server's token lifetime. Confirm actual behavior in the target environment. Retry only safe/read operations automatically.

### 3.4 M3 user context

Outside H5, the fallback call is:

```http
GET /m3api-rest/v2/execute/MNS150MI/GetUserData;metadata=false;maxrecs=100;excludempty=false?_rid=...
```

The returned item is copied into `IUserContext`. Relevant fields include `USID`, `CONO`, `DIVI`, `LANC`, `DTFM`, `DCFM`, `FADT`, and `LADT`; current company/division default from `CONO`/`DIVI`. ([M3 runtime:404-417,420-470,494-503][m3-user-load], [M3 types:13-206][m3-user-types])

**Recommendation:** load user context before MI data calls, or make company/division explicit in the load request. Do not assume the SDK's H5-only `tenant`, `theme`, or `ionApiUrl` values are present in an MNS150 response. ([M3 types:23-48][m3-user-types])

### 3.5 Field metadata for a known MI transaction

When `includeMetadata` or `typedOutput` is enabled for v2, the SDK issues another MI call after the data call:

```http
GET /m3api-rest/v2/execute/MRS001MI/LstAdtFieldInf
    ;metadata=false;maxrecs=100;excludempty=false
    ;returncols=FLNM,TYPE,LENG,FLDS
    ?MINM={program}&TRNM={transaction}&TRTP=O&_rid=...
```

Expected record fields are `FLNM`, `TYPE`, `LENG`, and `FLDS`. Type codes `A`, `N`, and `D` map to string, numeric, and date. The SDK filters metadata to requested output fields and stores it as a map keyed by field name. ([MI runtime:616-645,694-723][mi-metadata-call], [MI runtime:276-308][mi-metadata-types])

**Limitations:**

- This is not discovery of available programs/transactions; it describes fields for one known transaction.
- The metadata subrequest does not copy the original request's explicit `company`/`division`; it relies on the service's current user context. Confirm whether that matters for customized/company-specific MI definitions. ([MI runtime:694-708][mi-metadata-call])
- `typedOutput` uses JavaScript numbers and `Date` objects. For a cleansing system, that can lose decimal precision or introduce locale/date interpretation before the user asks for typing. ([MI runtime:922-957][mi-typed-output])

**Recommendation:** fetch and retain raw strings plus metadata initially. Apply explicit pandas dtype/date rules later in recipes, consistent with the current canonical contract's string-first policy. ([BUILD_PLAN.md:103-113][local-plan])

### 3.6 H5 form/session servlet

```http
POST /mne/servlet/MvxMCSvt
Content-Type: application/x-www-form-urlencoded

CLIENT=WebUI&CMDTP=LOGON&SID=...&IID=...&RID=...
```

**Verified commands and parameters:**

- `LOGON` adds `CLIENT=WebUI`; all requests may include `CMDTP`, `CMDVAL`, `SID`, `IID`, and `RID`. ([form service:393-445][form-http])
- `USER/M3USER_OPT` obtains environment information. The XML fields `Tenant`, `Version`, and `IonApiUrl` are parsed; ION base URL becomes `IonApiUrl + tenant`. Tenant `infor` is treated as single-tenant; any other tenant as multi-tenant. ([form service:160-255][form-environment])
- `RUN/BOOKMARK` sends `BM_*` bookmark parameters; `RUN/SEARCH` sends `STATELESS`, `SEARCH_PROGRAM`, `SEARCH_QUERY`, `SEARCH_VIEW`, `SEARCH_INQUIRY_TYPE`, `SEARCH_FILTER_FIELDS`, and `SEARCH_START_PANEL_FIELDS`. ([form service:51-87][form-commands], [Bookmark mapping:423-471][form-bookmark-params])
- `FNC/TRANSLATE` sends `LANC` and `CONSTANTS`. `QUIT` ends the form session. ([form runtime:47-59][form-translate], [form service:324-340][form-session])
- Responses are XML parsed into `sessionId`, `instanceId`, `principalUser`, `userData`, result/message fields, panels, controls, and list data. ([form parser:62-141][form-parser], [form response interface:58-184][form-response-types])

**Interpretation:** this is an interactive M3 UI/session protocol, not a tabular bulk API. It can be a fallback for UI-oriented extraction when no suitable MI exists, but panel/list parsing and pagination would be more fragile than MI. No generic export/download operation is exposed here.

### 3.7 Generic ION API request

`IonApiService.execute` accepts an arbitrary caller-supplied relative URL, prepends the configured ION base URL, adds the bearer/platform/source headers, and returns the HTTP body. It does not supply an M3 endpoint catalog. ([ION source:124-189][ion-execute], [ION request/context types:167-266][ion-types])

The repository contains sample-only ION calls such as:

- `/IDM/api/items/search?$includeCount=true&$limit=20&$offset=0&$query=MDS_File` for IDM, not M3 business data. ([IDM sample:27-101][idm-sample])
- `Mingle/SocialService.Svc/User/Detail` for Mingle Social, not M3 business data. ([Social sample:22-82][social-sample])

These examples demonstrate ION API transport only; they should not be treated as M3 Data Cleanser data endpoints.

---

## 4. Pagination, bulk loading, exports, and downloads

### Pagination

**Verified:**

- `MIServiceCore` has only a row cap (`maxrecs`, default 100). It has no generic page number, offset, continuation token, or cursor parameter. ([MI runtime:511-576][mi-url-build], [MI options:38-94][mi-options], [MI request types:131-154][mi-request-types])
- The infinite-paging sample implements application-level continuation for one specific transaction: `CRS610MI/LstByNumber`, page size 50, passing the previous page's last `CUNO` as the next request's `CUNO`, and stopping when fewer than 50 rows are returned. ([paging sample:67-90][paging-sample])
- That sample is not proof of a universal pagination contract. It has no boundary de-duplication and depends on the MI transaction's documented start-key semantics.

**Recommendation:** obtain the chosen MI transaction's official pagination rules before building a full extractor. Use a stable sort/key, explicit filters, bounded pages, deterministic ordering, duplicate detection at page boundaries, resumable progress, and an atomic final Parquet write. Do not infer a generic cursor from the sample.

### Exports and downloads

**Verified:** no dedicated M3 export/download client was found. MI returns JSON; forms return XML. Although `IHttpRequest.responseType` advertises `text`, `json`, `blob`, and `arraybuffer`, the default `AjaxHttpService` hardcodes an empty response type and reads `responseText`. ([HTTP types:12-37][http-types], [HTTP implementation:22-105][http-xhr])

**Unknown:** whether the target M3/ION deployment has a separate bulk-export, report, attachment, or document-download API, and what its limits/format/authentication are.

**Recommendation:** for the first integration, use documented MI list transactions rather than searching for undocumented export URLs. If bulk export is required, request the current official API documentation and administrator approval.

---

## 5. M3 environment and tenant requirements

| Requirement | Verified evidence | Practical consequence |
|---|---|---|
| M3 endpoint reachability | MI URLs are relative by default (`baseUrl = ''`), so browser apps rely on same-origin H5 hosting or a development proxy. A non-public `request['baseUrl']` is read by code but is not declared in `IMIRequest`. | A Python adapter must be given an explicit M3 base URL or ION API base URL. ([MI runtime:331][mi-static-base], [MI runtime:497-505][mi-default-base], [MI runtime:725-727][mi-base-url]) |
| H5 hosting | Production Odin apps can be installed under `/mne/apps/{name}` through H5 Administration; README says an M3UI-Administrator is required. | H5 installation is needed only if choosing the H5-hosted integration, not for a separate API client. ([README.md:198-217][readme-h5-install]) |
| Cloud / ION API | `IUserContext.ionApiUrl` documentation says ION API can only be used in cloud. CLI `.ionapi` base URL is `iu/ti`. | Confirm cloud tenancy and the correct ION host/tenant with the administrator. ([M3 types:37-48][m3-user-types], [CLI auth models:47-61][cli-auth-models]) |
| Tenant detection | H5 environment context derives tenant and ION URL from `MvxMCSvt` XML. `infor` means single-tenant; other values mean multi-tenant. | Useful for H5 discovery, but an external adapter should use administrator-provided configuration rather than assume it can call H5 session endpoints. ([form service:216-255][form-environment]) |
| On-premise version hint | Source warns that tenant information may require H5 10.3.1.0.277 or later on-prem. | This is a source warning about environment-context discovery, not a proven minimum for every MI endpoint. ([form service:241-250][form-environment]) |
| Browser dev proxy / CORS | Local apps cannot directly call backends due to cross-origin/redirect constraints; the proxy sets `Origin` to the target and `Referer` to `{target}/odin-dev-proxy`. | Python is not subject to browser CORS, but backend Origin/Referer checks may still matter, especially for form POSTs. ([README.md:126-130][readme-auth], [CLI proxy:66-93][cli-proxy]) |
| M3 permissions | The SDK supplies example transactions (`CRS610MI`, `MNS150MI`, `MRS001MI`) but no permission model or account provisioning. | The administrator must provide an authorized user/service identity and MI access. ([customer sample:73-147][customer-sample], [M3 runtime:404-417][m3-user-load], [MI runtime:694-708][mi-metadata-call]) |

---

## 6. Limitations and unsupported operations

### Verified source-level limitations

1. **Browser-oriented runtime.** The default transport uses `XMLHttpRequest`; form parsing uses `DOMParser`; H5 integration uses `window` and `parent.postMessage`; localhost detection uses `window.location`. The core being “without Angular dependencies” does not make it Node/Python compatible. ([HTTP implementation:22-56][http-xhr], [form parser:33-43][form-parser], [M3 runtime:355-368][m3-h5-host], [HttpUtil:523-529,635-645][http-util])
2. **No Python or Rust SDK.** Published packages are TypeScript/RxJS/Angular and a Node CLI. ([package metadata][pkg-core], [Angular package metadata][pkg-angular], [CLI package metadata][pkg-cli])
3. **No general endpoint discovery.** Callers provide program, transaction, record fields, output fields, or arbitrary ION URLs. ([MI request types:131-154][mi-request-types], [ION request types:167-197][ion-types])
4. **No credential creation.** `.ionapi` registration is performed in InforOS outside the SDK. ([issue #55][issue55])
5. **No generic pagination contract.** The only continuation example is transaction-specific sample code. ([MI URL builder:511-576][mi-url-build], [paging sample:67-90][paging-sample])
6. **No M3 bulk-export/download abstraction.** Data is JSON MI records or XML form panels; binary handling is not implemented by the default HTTP service. ([MI response parsers:779-919][mi-response-parsers], [form parser:102-141][form-parser], [HTTP implementation:22-105][http-xhr])
7. **MI core is not automatically ION-aware.** `isIonApi` is false; ION routing/header injection is development-proxy behavior. ([MI runtime:327-336][mi-ion-todo], [MI runtime:460-465][mi-ion-execute-http], [CLI proxy:96-139][cli-proxy])
8. **Development auth is not a production secret store.** Tokens/cookies are temporary plaintext files and are logged by the proxy. ([CLI token storage:173-187][cli-token-storage], [multi-tenant authenticator:46-101][mtauth-secrets])
9. **H5 launch is H5-only.** The API documentation states launch has no effect outside the H5 client. ([M3 types:302-313][m3-application-types])
10. **Samples are not API documentation.** Customer/bookmark samples demonstrate individual UI operations; IDM/Social samples demonstrate unrelated ION APIs. They do not establish bulk extraction support. ([customer sample:73-147][customer-sample], [bookmark sample:29-76][bookmark-sample], [IDM sample:52-101][idm-sample], [Social sample:42-82][social-sample])

### Unknown / must be confirmed

- Production support and exact route for M3 MI through ION API, including required platform/source headers and throttling rules.
- Supported non-interactive OAuth/client-credentials flow, refresh-token behavior, scopes, and secret rotation. The repository demonstrates a user browser implicit flow, not a complete machine-to-machine contract.
- Actual `JSESSIONID` domain/path/security/lifetime behavior and whether external applications may use it.
- Official list of MI programs/transactions for the required M3 data, including read/list pagination and field definitions.
- Backend limits for `maxrecs`, request size, concurrency, and large list transactions.
- Any separate export/report/attachment/download APIs and their response formats.
- Target M3 version, enabled v2 endpoints, CSRF behavior, and customer-specific MI customizations.

---

## 7. Historical: how this could inform a Python adapter

This section is **recommendation**, grounded in the verified behavior above and the project's current architecture.

### 7.1 Keep the SDK as a reference, not a dependency

Do not embed the TypeScript SDK, Angular, RxJS, or Puppeteer in the sidecar. Reimplement only the small required protocol surface in Python. The current project already routes large tables through Parquet and reserves `src_row` as a stable source-row identifier; an M3 loader should produce the same canonical table rather than introducing a second in-memory table path. ([BUILD_PLAN.md:35-48,82-113][local-plan], [current adapter:30-53][local-adapter])

A narrow sidecar operation could look like:

```text
m3_load_mi(connection_ref, program, transaction, input_fields,
           output_fields, company, division, output_path)
    -> { table_path, row_count, columns, metadata_ref, provenance_ref }
```

Rust should decide which session/target/recipe uses the load and enforce timeout/cancellation policy. Python should own HTTP mechanics, pandas normalization, and Parquet writing. This is an extension beyond the current `read_table(path, output_path)` seam and should be explicitly added to the adapter contract rather than hidden inside CSV handling. ([BUILD_PLAN.md:82-101][local-plan], [current adapter:56-65][local-adapter])

### 7.2 Authentication design

1. **Prefer an administrator-approved ION API user flow or supported machine-to-machine flow.** Use the `.ionapi` fields as configuration input, but obtain the current official production auth contract before implementation. The SDK's browser URL construction is a useful reference, not proof that implicit flow is appropriate for an installed desktop app. ([CLI auth models:44-69][cli-auth-models])
2. **If using interactive OAuth, use the system browser and an exact registered loopback redirect URI.** Capture the fragment token once, keep it in memory/protected storage, record expiry, and re-authenticate on expiry. Do not use the CLI's temporary plaintext files. ([CLI token capture:161-180][cli-token-capture], [CLI token storage:173-187][cli-token-storage])
3. **For direct M3 cloud access, treat H5 cookie acquisition as a separate problem.** The CLI visits `/mne` in a browser and extracts `JSESSIONID`. A Python sidecar cannot safely assume it can read an arbitrary browser's cookie jar. Ask the administrator whether direct API auth, ION API, or an approved session broker is supported. ([CLI login:109-115][cli-login], [CLI login:201-225][cli-cookie-wait])
4. **For direct M3 MI,** fetch CSRF as the SDK does and send `fnd-csrf-token`, with bounded caching and 404 fallback if confirmed. ([MI CSRF:409-505][mi-csrf])
5. **For ION-routed MI,** do not assume the H5 `/grid/rest/security/sessions/oauth` endpoint is externally callable. Use the authorized bearer token and confirm the production `/M3/m3api-rest` route and CSRF policy. The `/M3` prefix is evidenced in the development proxy, not in a production API specification. ([ION token load:191-243][ion-token-load], [CLI proxy:96-139][cli-proxy], [multi-tenant CSRF workaround:66-79][mtauth-csrf])
6. **Load `MNS150MI/GetUserData` or require explicit CONO/DIVI** before data calls. Keep tenant/environment/company/division in Rust-owned session configuration. ([M3 user load:404-491][m3-user-load])
7. **On 401, refresh/re-authenticate once and retry only safe reads.** The ION service models a single retry; MI business transactions are not automatically retried. ([ION execute:175-188][ion-execute], [ION retry policy:245-247][ion-retry], [MI runtime:386-389][mi-csrf-resilience])

### 7.3 Data-loading design

- Use documented MI **List** transactions where possible, with explicit `outputFields` and bounded `maxrecs`; do not loop single-record Get calls for bulk extraction. The changelog itself recommends one List transaction over many Gets. ([MI request guidance:103-154][mi-request-types], [CHANGELOG.md:13][changelog-csrf])
- Implement pagination per transaction documentation. The SDK's `CUNO` continuation sample is a starting example only. ([paging sample:67-90][paging-sample])
- Preserve raw strings initially. Request metadata with `MRS001MI/LstAdtFieldInf` when useful, but do not enable JavaScript-style `typedOutput` semantics in Python by default; numeric precision and date interpretation should be explicit recipe/schema decisions. ([MI typed output:922-957][mi-typed-output], [BUILD_PLAN.md:103-113][local-plan])
- Assign `src_row` once after deterministic ordering and duplicate handling. Never renumber it during recipes, validation, or export. ([BUILD_PLAN.md:103-113][local-plan])
- Write to a temporary Parquet file and atomically publish the table reference after a successful complete extract. Return only path/count/column/provenance metadata over the JSON sidecar protocol, not row data. ([BUILD_PLAN.md:35,82-113][local-plan])
- Store non-secret provenance such as environment alias, company/division, program/transaction, filters, extraction timestamp, page/cursor progress, and metadata reference. Do not store bearer tokens, cookies, or `.ionapi` secrets in Parquet or command output.
- Distinguish transport failures, authentication failures, CSRF failures, and MI soft errors. The SDK's v2 parser shows that an HTTP 200 can still contain an MI failure, and HTTP 400 can contain a structured MI error body. ([MI v2 errors:648-774][mi-v2-errors])
- Because the current sidecar processes JSON lines serially, a long extract can block unrelated pandas operations. Use a dedicated worker thread/process inside Python or a separate Rust-supervised transport worker, while preserving the existing persistent-sidecar startup benefit. ([current adapter:68-81][local-adapter], [Rust sidecar supervisor:56-111][local-rust-adapter])

### 7.4 Security and operational recommendations

- Never return credentials to the Svelte frontend or log authorization/cookie headers.
- Do not bundle `.ionapi` files or client secrets in the installer. Use an administrator-approved per-user or service credential mechanism.
- Validate TLS certificates; restrict allowed environment hosts; redact query values that may contain sensitive filters.
- Use Windows credential protection for any persisted refresh material, and keep only an opaque connection reference in Rust/UI state.
- Record token/cookie expiry and test re-authentication explicitly; the SDK CLI does not provide a complete refresh implementation. ([CLI token storage:173-180][cli-token-storage])
- Treat M3 change transactions as out of scope for the first read-only loader. Automatic retries of writes require idempotency guarantees not provided by this SDK.

---

## 8. What is still needed from an M3 administrator or official API documentation

1. **Environment identification:** on-premise vs cloud, single- vs multi-tenant, M3 H5 base URL, ION API host/tenant, and test vs production URLs.
2. **Approved authentication:** whether the desktop app may use user OAuth, ION API, direct M3 session cookies, basic auth, or a service account; exact redirect URI, scopes, token lifetime, refresh/rotation, and non-interactive options.
3. **Authorized registration:** an `.ionapi` file or equivalent created through InforOS by someone with the required portal rights, plus guidance on permitted use and secret storage. ([issue #55][issue55])
4. **M3 identity and permissions:** user/service account, allowed companies/divisions, MI program/transaction permissions, field-level restrictions, and network allowlisting.
5. **Official MI/API documentation for the target data:** program and transaction names, mandatory/optional inputs, output fields, filters/sorting, pagination/start-key semantics, `maxrecs` limits, and expected null/empty behavior.
6. **Version confirmation:** whether `/m3api-rest/v2` is enabled and supported for the chosen transactions, or whether v1 is required. The SDK defaults to v2 but permits v1 temporarily. ([MI version:327-341][mi-version], [MI default version:474-480][mi-default-version], [CHANGELOG.md:64-84][changelog-8])
7. **CSRF/session policy:** direct M3 CSRF requirements and lifetime; ION API CSRF behavior; cookie domain/path/security/timeout; Origin/Referer requirements.
8. **Production ION routing:** confirmation of the `/M3/m3api-rest` route, required `x-infor-ionapi-*` headers, throttling/quotas, and error semantics. These are only partially evidenced by development tooling. ([CLI proxy:96-139][cli-proxy], [ION headers:45-62][ion-headers])
9. **Bulk strategy:** approved MI list transactions and expected volumes, or official documentation for a separate export/report/download API if MI extraction is unsuitable.
10. **H5 administration only if needed:** M3UI-Administrator access to install an H5-hosted Odin application. This is not inherently required for an external API adapter. ([README.md:198-217][readme-h5-install])

---

## 9. Suggested verification spike

Before committing to a production integration:

1. Obtain administrator-provided URLs, auth configuration, and one read-only MI List transaction with official documentation.
2. In a controlled test environment, reproduce the exact v2 GET, including `returncols`, `maxrecs`, `cono`/`divi`, and `_rid`.
3. Verify CSRF behavior for direct M3 and the approved ION route separately.
4. Capture real success, empty, MI-error, HTTP-400, 401, and expired-session responses; compare them with the parser shapes above.
5. Fetch `MRS001MI/LstAdtFieldInf` and verify field names/types/lengths against actual records.
6. Test page boundaries, duplicates, stable ordering, maximum page size, and resumability using the transaction's documented continuation rule.
7. Implement a Python spike that writes canonical Parquet with `src_row`, then verify row count, columns, string preservation, and provenance with the existing Rust/Polars inspection path.
8. Test token/cookie expiry and re-authentication without exposing secrets to logs or the frontend.

Until those steps pass, endpoint behavior beyond the source-evidenced protocol should be treated as **unknown**, not as a guaranteed public API contract.

---

## Source key

All GitHub source links are pinned to commit `6a89ffca1397e13850900405091df82bc76aad2b`.

[repo-api]: https://api.github.com/repos/infor-cloud/m3-h5-sdk
[npm-core]: https://registry.npmjs.org/@infor-up%2fm3-odin/latest
[npm-cli]: https://registry.npmjs.org/@infor-up%2fm3-odin-cli/latest
[typedoc]: https://infor-cloud.github.io/m3-h5-sdk/m3-odin/docs/
[issue55]: https://github.com/infor-cloud/m3-h5-sdk/issues/55#issuecomment-651713612
[readme-purpose]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/README.md#L3-L9
[readme-auth]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/README.md#L126-L148
[readme-mi]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/README.md#L268-L283
[readme-h5-install]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/README.md#L198-L217
[pkg-core]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/package.json#L2-L20
[pkg-angular]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin-angular/package.json#L2-L23
[pkg-cli]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/package.json#L2-L35
[public-api]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/public-api.ts#L1-L8
[changelog-8]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/CHANGELOG.md#L64-L90
[changelog-errors]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/CHANGELOG.md#L15-L62
[changelog-csrf]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/CHANGELOG.md#L5-L13
[changelog-proxy-csrf]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/CHANGELOG.md#L287-L294
[changelog-login-cloud]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/CHANGELOG.md#L92-L105
[mi-version]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L327-L341
[mi-default-version]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L474-L480
[mi-ion-todo]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L327-L336
[mi-ion-execute-http]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L460-L465
[mi-execute]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L474-L576
[mi-url-build]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L511-L576
[mi-company-division]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L484-L544
[mi-http-request]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L361-L371
[mi-transaction-requests]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L583-L624
[mi-csrf]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L343-L624
[mi-csrf-resilience]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L323-L457
[mi-metadata-call]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L616-L723
[mi-metadata-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L276-L308
[mi-typed-output]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L922-L957
[mi-v2-response]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L842-L919
[mi-v2-errors]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L648-L774
[mi-has-errors]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L894-L898
[mi-v1-response]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L729-L837
[mi-v1-metadata]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L960-L985
[mi-response-parsers]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L779-L919
[mi-static-base]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L327-L336
[mi-default-base]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L497-L505
[mi-base-url]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L725-L727
[mi-request-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/types.ts#L103-L154
[mi-options]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/types.ts#L38-L94
[mi-tests-v2]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/mi-service-core.spec.ts#L143-L157
[mi-tests-v2-errors]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/mi-service-core.spec.ts#L159-L219
[mi-tests-v1]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/mi-service-core.spec.ts#L108-L140
[mi-tests-v1-metadata]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/mi-service-core.spec.ts#L466-L497
[ion-core]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/ion.ts#L73-L189
[ion-execute]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/ion.ts#L124-L189
[ion-retry]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/ion.ts#L245-L247
[ion-token-load]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/ion.ts#L191-L243
[ion-dev-token]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/ion.ts#L85-L96
[ion-headers]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/ion.ts#L45-L62
[ion-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/types.ts#L167-L266
[m3-h5-host]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/m3/runtime.ts#L291-L368
[m3-launch]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/m3/runtime.ts#L543-L565
[m3-user-load]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/m3/runtime.ts#L310-L503
[m3-user-context]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/m3/runtime.ts#L476-L491
[m3-user-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/m3/types.ts#L13-L206
[m3-application-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/m3/types.ts#L302-L313
[form-http]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/service.ts#L393-L445
[form-environment]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/service.ts#L160-L255
[form-commands]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/service.ts#L51-L87
[form-session]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/service.ts#L324-L340
[form-bookmark-params]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/base.ts#L423-L471
[form-translate]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/runtime.ts#L47-L59
[form-parser]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/parser.ts#L33-L141
[form-response-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/form/base.ts#L58-L184
[http-xhr]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/http.ts#L22-L105
[http-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/types.ts#L12-L37
[http-util]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/util.ts#L523-L645
[cli-auth-config]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login.ts#L59-L193
[cli-auth-models]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login/models.ts#L4-L69
[cli-login]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login.ts#L90-L127
[cli-read-config]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login.ts#L190-L193
[cli-token-capture]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login.ts#L161-L180
[cli-token-storage]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login.ts#L173-L187
[cli-cookie-wait]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login.ts#L201-L225
[cli-config-update]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login.ts#L130-L148
[cli-login-cloud]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/login/login-cloud.ts#L10-L41
[cli-proxy]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/commands/serve.ts#L66-L139
[mtauth-cookies]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/mtauth.cts#L46-L64
[mtauth-csrf]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/mtauth.cts#L66-L79
[mtauth-secrets]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/mtauth.cts#L46-L101
[mtauth-token-expiry]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/cli/src/mtauth.cts#L80-L95
[paging-sample]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/src/app/soho-app/samples/infinite-paging/customer-paging.service.ts#L67-L90
[customer-sample]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/src/app/soho-app/samples/customer/customer.component.ts#L73-L147
[bookmark-sample]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/src/app/soho-app/samples/bookmark/bookmark.component.ts#L29-L76
[idm-sample]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/src/app/soho-app/samples/idm/idm-data.service.ts#L27-L101
[social-sample]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/src/app/soho-app/samples/ionapi-social/ionapi-social.component.ts#L22-L82
[local-plan]: BUILD_PLAN.md
[local-adapter]: ../python_adapter/adapter.py
[local-rust-adapter]: ../src-tauri/src/adapter.rs
