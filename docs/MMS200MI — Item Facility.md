MMS200MI
API Reference · http://example.io
Contents
Add Item Facility
GET
 Add Item Facility /AddItmFac
Add Item Facility
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
1/5

GET
/AddItmFac
Add Item Facility
Add Item Facility
REQUEST · Content-Type: application/json
Query Parameters
Name
Type
Required
Description
FACI required
string
Yes
Facility(3)
ITNO required
string
Yes
Item number(15)
CONO
number
No
Company(3)
LEA4
number
No
Administrative lead time(3)
CSNO
string
No
Customs statistical number(16)
SPFA
number
No
Conversion factor supplementary U/M(17)
ORCO
string
No
Country of origin(3)
APPR
number
No
Average cost(19)
UCOS
number
No
Cost price(19)
SOCO
number
No
Ordering cost(19)
EXPC
number
No
Yield percentage(7)
BQTY
number
No
Batch quantity(17)
BQTM
number
No
Batch quantity method(1)
LLCM
number
No
Lowest level - BoM(2)
DLET
number
No
MO lead time method(1)
DLEF
number
No
Dynamic lead time fence - MO(3)
DIDY
number
No
Flow order planning(1)
DIDF
number
No
Flow order fence(3)
PRRA
number
No
Production rate(1)
TRHC
number
No
Throughput rate of capacity/day(7)
MARC
number
No
MO reservations(1)
JITF
number
No
Orderless production(1)
REWH
string
No
Main warehouse(3)
OPFQ
number
No
Optimal on-hand balance - facility(17)
FANO
number
No
On-hand balance - facility(17)
FANQ
number
No
On-hand balance for inspection -facility(17)
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
2/5

Name
Type
Required
Description
FANR
number
No
Rejected on-hand balance - facility(17)
FATM
number
No
On-hand balance method - facility(1)
WCLN
string
No
Production line(8)
EDEC
string
No
Method for expiry date excess control(2)
AUGE
number
No
Automatic creation of MO(1)
ECCC
string
No
Consumption code - trade stat (TST)(4)
ECAR
string
No
Area/state(2)
CPRI
string
No
Customs procedure - import(5)
CPRE
string
No
Customs procedure - export(5)
WSCA
string
No
Costing model - purchasing(6)
PRCM
string
No
Costing model - product costing(6)
PLAP
string
No
Planning process(15)
PLUP
string
No
Push process(15)
SCMO
string
No
Costing model - sales price(6)
CPL0
number
No
Calculate price for line type 0(1)
CPL1
number
No
Calculate price for line type 1(1)
CPL2
number
No
Calculate price for line type 2(1)
PPL0
number
No
Preliminary price for line type 0(1)
PPL1
number
No
Preliminary price for line type 1(1)
PPL2
number
No
Preliminary price for line type 2(1)
TXID
number
No
Text identity(13)
DTID
number
No
Data identity(13)
CPDC
number
No
Costing decimal places(1)
COCD
number
No
Item cost quantity(5)
EVGR
string
No
Environment group(2)
VAMT
number
No
Inventory accounting method(1)
LAMA
number
No
Minimum accepted contributn margin ratio(7)
GRTI
string
No
Group technology class(10)
MOLL
number
No
MO leadtime limit(7)
CRTM
number
No
Critical material(1)
DICM
string
No
Costing model - distribution(6)
ACRF
string
No
User-defined accounting control object(8)
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
3/5

Name
Type
Required
Description
STCW
number
No
Catch weight approved on hand balance(17)
RJCW
number
No
Catch weight rejected on hand balance(17)
QUCW
number
No
Catch weight for inspection on hand bal(17)
CAWC
number
No
Catch weight cost(1)
CPUN
string
No
Standard cost price unit of measure(3)
COFA
number
No
Conversion factor(17)
ALTS
number
No
Alternate structures(1)
SQCO
string
No
Sequencing code(10)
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
10/24/26, 4:18 PM
MMS200MI — API Reference
about:blank
4/5

Name
Type
Required
Description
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
5/5
