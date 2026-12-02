# MCO-060 field origins and conversion sources

**Status:** Research note for [Define the cleansing plan and conversion-table model](https://github.com/msbuk1/M3DataCleanser/issues/13).

**Source:** `MCO-060A_Business_Data_Definitions_M3_CS_FoodBeverage_Example.xlsm`, version 1.2 (last updated 2022-09-23). The workbook contains 31 sheets and 1,404 parsed field rows across the item, customer, supplier, order-type, product-structure, and order-type-default definition sheets.

**Tenant metadata check:** cached M3 metadata version `16.0.0.20260923084334.10` for `ICSGDENA002_DEV` (`master-columns-v1.json`, `tables.json`).

## What the workbook establishes

The `F4 Function` column names the **maintenance program** for a field, not necessarily the physical table. That distinction matters:

- A program such as `CRS045` may maintain a code table whose values live in `CSYTAB`.
- A program such as `CRS075` may maintain a dedicated table (`CQLICP` for payment-term detail).
- A program such as `CRS620` may maintain a master table (`CIDMAS`) that is also exposed through an MI transaction.
- `CSYPAR` holds company/division parameters, not general-purpose code lists.

The cached metadata confirms the two generic stores:

| Store | Key columns | Value columns | Use |
|---|---|---|---|
| `CSYTAB` | `CTCONO`, `CTDIVI`, `CTLNCD`, `CTSTCO`, `CTSTKY` | `CTPARM`, `CTTX15`, `CTTX40` | Code tables selected by `STCO` |
| `CSYPAR` | `CPCONO`, `CPDIVI`, `CPSTCO` | `CPPARM` | Company/division parameters |

Dedicated reference tables seen in the cache include `CCCSET` (country), `CQLICP` (payment-term detail), `MITWHL` (warehouse), `CFACIL` (facility), `OCUSMA` (customer), `CIDMAS` (supplier), and `CIDVEN` (supplier purchase accounting).

## Supplier master fields (CRS620 / CRS624)

| Target field | M3 field | File | Program | Length | Required | Reference source | Workbook evidence |
|---|---|---|---:|---:|---|---|---|
| Supplier number | `IDSUNO` | `CIDMAS` | `CRS620` | 10 | Y | — | Suppliers, row 4 |
| Supplier name | `IDSUNM` | `CIDMAS` | `CRS620` | 36 | Y | — | Suppliers, row 6 |
| Status | `IDSTAT` | `CIDMAS` | `CRS620` | 2 | Y | Status convention | Suppliers, row 8; comments say 10 = preliminary, 20 = active |
| Language | `IDLNCD` | `CIDMAS` | `CRS620` | 2 | — | `CSYTAB` / `CRS010` (candidate) | Suppliers, row 11 |
| Phone | `IDPHNO` | `CIDMAS` | `CRS620` | 16 | — | — | Suppliers, row 12 |
| Country | `IDCSCD` | `CIDMAS` | `CRS620` | 3 | Y | `CCCSET` / `CRS045` | Suppliers, row 16 |
| State | `IDECAR` | `CIDMAS` | `CRS620` | 2 | — | `CSYSTS` / `CRS046` | Suppliers, row 17 |
| Supplier group | `IISUCL` | `CIDVEN` | `CRS624` | 3 | Y | `CSYTAB 150` / `CRS150` (candidate) | Supplier Purchase Accounting, row 5 |
| Quality class | `IIQUCL` | `CIDVEN` | `CRS624` | 2 | — | `PPS020` | Supplier Purchase Accounting, row 8 |
| Delivery terms | `IITEDL` | `CIDVEN` | `CRS624` | 3 | Y | `CRS065` | Supplier Purchase Accounting, row 17 |
| Packaging terms | `IITEPA` | `CIDVEN` | `CRS624` | 3 | Y | `CRS125` | Supplier Purchase Accounting, row 19 |
| Freight terms | `IITEAF` | `CIDVEN` | `CRS624` | 3 | — | `CRS126` | Supplier Purchase Accounting, row 20 |
| Currency | `IICUCD` | `CIDVEN` | `CRS624` | 3 | Y | `CSYTAB 055` / `CRS055` (candidate; rates in `CCURRA`) | Supplier Purchase Accounting, row 34 |
| Payment terms | `IITEPY` | `CIDVEN` | `CRS624` | 3 | Y | `CQLICP` / `CRS075` | Supplier Purchase Accounting, row 38 |
| Payment method (AP) | `IIPYME` | `CIDVEN` | `CRS624` | 3 | Y | `CRS071` | Supplier Purchase Accounting, row 39 |

The supplier extract does **not** define an email or a general description field. Those source columns must be confirmed against the target MI input metadata before they can be approved.

## Customer master fields (CRS610)

| Target field | M3 field | File | Program | Length | Required | Reference source | Workbook evidence |
|---|---|---|---:|---:|---|---|---|
| Customer number | `OKCUNO` | `OCUSMA` | `CRS610` | 10 | Y | — | Customers, row 4 |
| Status | `OKSTAT` | `OCUSMA` | `CRS610` | 2 | Y | Status convention | Customers, row 5 |
| Name | `OKCUNM` | `OCUSMA` | `CRS610` | 36 | Y | — | Customers, row 8 |
| Phone | `OKPHNO` | `OCUSMA` | `CRS610` | 16 | — | — | Customers, row 13 |
| Country | `OKCSCD` | `OCUSMA` | `CRS610` | 3 | — | `CCCSET` / `CRS045` | Customers, row 19 |
| Customer group | `OKCUCL` | `OCUSMA` | `CRS610` | 3 | Y | `CSYTAB 145` / `CRS145` (candidate) | Customers, row 32 |
| Delivery terms | `OKTEDL` | `OCUSMA` | `CRS610` | 3 | Y | `CRS065` | Customers, row 58 |
| Packaging terms | `OKTEPA` | `OCUSMA` | `CRS610` | 3 | Y | `CRS125` | Customers, row 64 |
| Payment terms | `OKTEPY` | `OCUSMA` | `CRS610` | 3 | Y | `CQLICP` / `CRS075` | Customers, row 110 |
| Currency | `OKCUCD` | `OCUSMA` | `CRS610` | 3 | Y | `CSYTAB 055` / `CRS055` (candidate) | Customers, row 114 |
| Payment method (AR) | `OKPYCD` | `OCUSMA` | `CRS610` | 3 | — | `CRS076` | Customers, row 130 |

## Item and warehouse fields used by the current targets

| Target field | M3 field | File | Program | Length | Reference source | Workbook evidence |
|---|---|---|---:|---:|---|---|
| Item group | `MMITGR` | `MITMAS` | `MMS001` | 8 | `CSYTAB 025` / `CRS025` (candidate) | Item Master, row 12 |
| Product group | `MMITCL` | `MITMAS` | `MMS001` | 5 | `CSYTAB 035` / `CRS035` (candidate) | Item Master, row 13 |
| Basic UOM | `MMUNMS` | `MITMAS` | `MMS001` | 3 | `MMS015` | Item Master, row 11 |
| Currency | `MMCUCD` | `MITMAS` | `MMS001` | 3 | `CSYTAB 055` / `CRS055` (candidate) | Item Master, row 84 |
| Warehouse | `MBWHLO` | `MITBAL` | `MMS002` | 3 | `MITWHL` / `MMS005` | Item Warehouse, row 4 |
| Facility | `MBFACI` | `MITBAL` | `MMS002` | 3 | `CFACIL` / `CRS008` | Item Warehouse, row 29 |
| Country of origin | `M9ORCO` | `MITFAC` | `MMS003` | 3 | `CCCSET` / `CRS045` | Item Facility, row 8 |
| Product facility | `PHFACI` | `MPDHED` | `PDS001` | 3 | `CFACIL` / `CRS008` | Product Header, row 4 |

## Consequences for the cleansing/conversion model

1. **Reference first.** A conversion table should declare its source: `CSYTAB` code table, `CSYPAR` parameter, dedicated M3 table, MI API, curated table, or custom CSV. Custom CSV is the fallback, not the default.
2. **Separate aliases from M3 values.** `templates/code_tables.json` already carries customer-friendly aliases such as `N30`, `NET 30`, and `30 DAYS`. Keep that alias layer separate from the M3 code and record both in the conversion table.
3. **Check target length before upload.** `IITEPY`, `IISUCL`, `OKCUCL`, `IDCSCD`, and `IICUCD` are three characters. `NET30` (5) and `NAT01` (5) cannot load into those fields. Use three-character codes (for example `N30`) with a separate description, or map to a longer custom field. This must be a blocking validation, not a truncation.
4. **Record confidence.** `CCCSET`, `CQLICP`, `MITWHL`, and `CFACIL` are metadata-evidenced. `CSYTAB 055/145/150` and `CSYTAB 010` are candidate STCO values until confirmed against the tenant. The UI must show that difference.
5. **CSYPAR is for parameters.** No workbook field establishes a CSYPAR value list for these conversions. Treat CSYPAR as the source for company/division defaults, not for code lists such as payment terms or groups.
6. **F4 program is not an API promise.** `CRS620`, `CRS610`, and `MMS005` have MI programs; `CRS045`, `CRS075`, `CRS145`, and `CRS150` may need table reads or different MI coverage. Confirm the read path per reference table.
7. **Snapshot provenance.** The reference table version must be captured with the metadata snapshot and recorded on the approval evidence chain. Coverage and length checks must be re-run when the table or target metadata changes.
8. **Scope.** M3 reference values are shared per tenant; aliases, draft mappings, and custom CSVs are project-scoped. A finished plan can be promoted to a reusable template later.

## Open questions for issue #13

- **Confirmed source:** `CRS175MI/LstGeneralCode` reads CSYTAB by the `STCO`
  constant (for example `CSCD` countries, `TEPY` payment terms); return fields
  are `STKY` (key) and `TX15`/`TX40` (name/description). Live on
  `ICSGDENA002_DEV` company 750: TEPY 14, CSCD 278, UNIT 49, CUCD 209. `STCO`
  is a query parameter and `STKY` is an exact filter, not a page cursor.
- Confirm the actual `CSYTAB` `STCO` values for currencies, customer groups, supplier groups, and language on the target tenant.
- Confirm whether payment terms resolve from `CQLICP` alone or from a `CSYTAB 075` header plus `CQLICP` detail.
- Confirm which reference tables are readable through ION API/MI and which require a table-read endpoint.
- **Decided:** target-length overflow blocks approval. There is no truncation or override path in release 1; the consultant must choose a shorter code or a different target field.
- **Decided:** M3 reference values are shared per tenant; aliases, draft mappings, and custom CSVs are project-scoped. A finished plan can later be promoted to a reusable template.

## Prototype

The throwaway UI prototype at `src/routes/prototype/cleansing-plan/` (branch `prototype/cleansing-plan`, uncommitted working tree) shows:

- the ordered pipeline + column value trace as the authoring shape;
- the canvas as a migration-set view: target runs in suggested load order, upstream dependencies, cross-target checks, approval gates, and a handoff back to the current target pipeline;
- reference-source badges and confidence on every conversion table;
- coverage and unmapped-value warnings;
- target-field length warnings for `IITEPY`/`IISUCL`;
- field-origin lines from this workbook;
- save, export, add-action, enable/disable, and table-management interactions.

The migration-set view also carries a future `OIS005 · Customer items` card outside the release-1 curated target set, showing where customer-item preparation would attach once the target set expands.
