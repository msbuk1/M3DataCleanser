MMS200MI
API Reference · http://example.io
Contents
Add Item Basic
GET
 Add Item Basic /AddItmBasic
Add Item Basic
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
1/6

GET
/AddItmBasic
Add Item Basic
Add Item Basic
REQUEST · Content-Type: application/json
Query Parameters
Name
Type
Required
Description
STAT required
string
Yes
Status(2)
ITNO required
string
Yes
Item number(15)
ITDS required
string
Yes
Name(60)
RESP required
string
Yes
Responsible(10)
UNMS required
string
Yes
Basic unit of measure(3)
ITTY required
string
Yes
Item type(3)
MABU required
number
Yes
Make/buy code(1)
PRVG required
string
Yes
Commission group(2)
CONO
number
No
Company(3)
FUDS
string
No
Description 2(120)
DWNO
string
No
Drawing number(20)
ITGR
string
No
Item group(8)
ITCL
string
No
Product group(5)
BUAR
string
No
Business area(3)
TPCD
number
No
Item category(2)
CHCD
number
No
Configuration code(1)
STCD
number
No
Inventory accounting(1)
BACD
number
No
Lot numbering method(1)
VOL3
number
No
Volume(17)
NEWE
number
No
Net weight(17)
GRWE
number
No
Gross weight(17)
BYPR
number
No
By/co-product code(1)
WAPC
number
No
Normal waste percentage(7)
QACD
number
No
Inspection code(1)
EPCD
number
No
Yield calculation(1)
POCY
number
No
Normal potency(7)
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
2/6

Name
Type
Required
Description
ACTI
number
No
Active or catch weight item(1)
HIE1
string
No
Hierachy level 1(15)
HIE2
string
No
Hierachy level 2(15)
HIE3
string
No
Hierachy level 3(15)
HIE4
string
No
Hierachy level 4(15)
HIE5
string
No
Hierachy level 5(15)
GRP1
string
No
Search group 1(15)
GRP2
string
No
Search group 2(15)
GRP3
string
No
Search group 3(15)
GRP4
string
No
Search group 4(15)
GRP5
string
No
Search group 5(15)
CFI1
string
No
User-defined field 1 - item(10)
CFI2
number
No
User-defined field 2 - item(17)
CFI3
string
No
User-defined field 3 - item(3)
CFI4
string
No
User-defined field 4 - item(5)
CFI5
string
No
User-defined field 5 - item(1)
TXID
number
No
Text identity(13)
ECMA
number
No
ECO managed(1)
PRGP
string
No
Procurement group(3)
INDI
number
No
Lot control method(1)
PUUN
string
No
Purchase order U/M(3)
ALUC
number
No
Alternate U/M in use(1)
IEAA
number
No
Item exists as alias identity(1)
EXPD
number
No
Expiration date method(1)
GRMT
string
No
Goods receiving method(3)
HAZI
number
No
Danger indicator(1)
SALE
number
No
Sales item(1)
TAXC
string
No
Tax code customer/address(3)
ATMO
string
No
Attribute model(10)
ATMN
number
No
Attribute managed(1)
TPLI
string
No
Template item number(15)
FCU1
number
No
Estimated consumption free capacity unit(13)
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
3/6

Name
Type
Required
Description
ALUN
string
No
Alternate U/M(3)
IACP
number
No
Attribute-controlled item(1)
HDPR
string
No
Main product(15)
AAD0
number
No
Extended QA used(1)
AAD1
number
No
Generate txt from text template(1)
CHCL
number
No
Charge calculation(1)
ITRC
number
No
Individual item tracing(1)
VTCP
number
No
VAT code - purchase(2)
VTCS
number
No
VAT code - sales(2)
ECVE
string
No
Revision number(4)
GRTI
string
No
Group technology class(10)
DCCD
number
No
Number of decimal places(1)
PDCC
number
No
Number of price decimal places(1)
ACRF
string
No
User-defined accounting control object(8)
EVGR
string
No
Envirenment group(2)
GRTS
string
No
Distribution group technology(5)
ETRF
string
No
External instruction(3)
CAWP
number
No
Catch weight mode(1)
CWUN
string
No
Catch weight unit of measure(3)
CPUN
string
No
Standard cost price unit of measure(3)
MOTP
string
No
Model/site(15)
ACMC
string
No
Compatibility code(15)
ITRU
number
No
Included in territorial roll-up(1)
TECR
string
No
Core terms(3)
EXCA
number
No
Exchangeable(1)
ACCG
string
No
Acceptance group(8)
CCCM
string
No
Costing model - core charge(6)
CCI1
string
No
Core charge item number(15)
CRI1
string
No
Core remain item number(15)
HVMT
number
No
Harvest Method(1)
ITNE
string
No
Extended item number(40)
SPGV
number
No
Specific gravity(11)
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
4/6

Name
Type
Required
Description
AUTC
number
No
Issue message(1)
RIDE
string
No
Reference identity(10)
RIDC
number
No
Reference identity code(1)
RNRI
number
No
Returnable / non returnable indicator(1)
SAFC
string
No
Suppliers ABC code(1)
RMSG
number
No
Returnable message(1)
PDLN
string
No
Product line(10)
CPGR
string
No
Composition group(15)
SUME
number
No
Sublot method(1)
SUMP
string
No
Sublot policy(3)
QMGP
string
No
Quality group(10)
SPUC
number
No
Fixed or dynamic sales price U/M(1)
QIRQ
number
No
Quality inspected(1)
SPIH
number
No
Inherit specs(1)
SRGR
number
No
Supplier rebate generating(1)
FRAG
number
No
Fragility(2)
cono
string
No
The company context to use. Defaults to user default
divi
string
No
The division context to use. Defaults to user default
lanc
string
No
The language code to use. Defaults to user default
locale
string
No
The locale to use
timeZone
string
No
The time zone to use
maxrecs
string
No
Max number of records returned. 0 is unlimited
dateformat
string
No
Date format to use
excludeempty
string
No
When true, empty fields are omitted in response
righttrim
string
No
When true, all values are right trimmed in response
returncols
string
No
A comma separated list of column names that should be included in
the response. Defaults to all columns
format
string
No
Controls output JSON format
extendedresult
string
No
Show transaction parameters in the response
Headers
Name
Type
Required
Description
positionkey
string
No
The position in a table to start reading from
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
5/6

RESPONSES
200 — The transaction was executed as requested
Body
Name
Type
Required
Description
results
array
No
—
wasTerminated
boolean
No
—
terminationReason
string
No
—
nrOfSuccessfullTransactions
integer
No
e.g. 1
nrOfNotProcessedTransactions
integer
No
—
nrOfFailedTransactions
integer
No
—
terminationErrorType
string
No
—
bulkJobId
string
No
—
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
6/6
