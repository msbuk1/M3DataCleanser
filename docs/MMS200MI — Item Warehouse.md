MMS200MI
API Reference · http://example.io
Contents
Add Item Warehouse
GET
 Add Item Warehouse /AddItmWhs
Add Item Warehouse
10/24/26, 4:19 PM
MMS200MI — API Reference
about:blank
1/7

GET
/AddItmWhs
Add Item Warehouse
Add Item Warehouse
REQUEST · Content-Type: application/json
Query Parameters
Name
Type
Required
Description
WHLO required
string
Yes
Warehouse(3)
ITNO required
string
Yes
Item number(15)
ALMT required
number
Yes
Allocation method(1)
STMT required
number
Yes
Storage method(1)
SPMT required
number
Yes
Issue method(1)
RESP required
string
Yes
Responsible(10)
PLCD required
string
Yes
Planning policy(2)
ABCD required
string
Yes
ABC class - volume(1)
ABFC required
string
Yes
ABC class - frequency(1)
ACOC required
string
Yes
ABC class - contribution(1)
PUIT required
number
Yes
Acquisition code(1)
ORTY required
string
Yes
Order type(3)
FACI required
string
Yes
Facility(3)
STRL required
number
Yes
History storage method(1)
STAT required
string
Yes
Status(2)
CPCD required
string
Yes
CTP policy(3)
CONO
number
No
Company(3)
STQT
number
No
On-hand balance approved(17)
QUQT
number
No
On-hand balance for inspection(17)
RJQT
number
No
Rejected on-hand balance(17)
ALQT
number
No
Allocated quantity - basic U/M(17)
AVAL
number
No
Allocatable on-hand balance(17)
PLQT
number
No
Picking list quantity - basic U/M(17)
COMG
number
No
Container management(1)
STTX
string
No
Note(30)
ORQT
number
No
Ordered quantity - basic U/M(17)
10/24/26, 4:19 PM
MMS200MI — API Reference
about:blank
2/7

Name
Type
Required
Description
REQT
number
No
Reserved quantity(17)
RLQT
number
No
Reserved quantity to backorder(17)
REQP
number
No
Reserved quantity - planned orders(17)
IDDT
string
No
Last receipt date(10)
ODDT
string
No
Last issue date(10)
INDT
string
No
Latest physical inventory date(10)
PRDC
number
No
Priority date selection(1)
INCD
string
No
Physical inventory cycle(3)
NUIN
number
No
Number of records for physical inventory(4)
USYE
number
No
Annual usage(17)
AVST
number
No
Average on-hand balance(17)
DILE
number
No
Projected on-hand at end of lead time(17)
BUYE
string
No
Buyer(10)
SUNO
string
No
Supplier number(10)
WHTY
string
No
Warehouse type(2)
WHSY
string
No
Warehouse subtype(1)
INSC
number
No
Statistics storage group(1)
DIGR
string
No
Distribution group(2)
WHSL
string
No
Location(10)
SLTP
string
No
Stock zone(2)
NUS7
number
No
Number of balance IDs(7)
TOMU
number
No
Issue multiple(17)
WHLT
string
No
Location type(2)
PISE
string
No
Warehouse equipment(2)
MABC
string
No
ABC class - manual(1)
ABCM
number
No
ABC method - volume(1)
ABFM
number
No
ABC method - frequency(1)
ACOM
number
No
ABC method - contribution(1)
PRIF
number
No
Priority value(3)
SODY
number
No
Run-out time(3)
REOP
number
No
Reorder point(17)
OPOM
number
No
Reorder point method(1)
10/24/26, 4:19 PM
MMS200MI — API Reference
about:blank
3/7

Name
Type
Required
Description
SSQT
number
No
Safety stock(17)
SSMT
number
No
Safety stock method(1)
MSSQ
number
No
Manual safety stock(17)
SSDA
number
No
Safety stock unit(3)
SCGR
number
No
Service level(5)
MXST
number
No
Maximum stock(17)
MXSM
number
No
Maximum stock method(1)
MXPC
number
No
Maximum stock percentage(3)
EOQT
number
No
Order quantity(17)
EOQM
number
No
Order policy(2)
EQDA
number
No
Economical order quantity days(3)
YEQT
number
No
Annual demand(17)
YEQM
number
No
Annual demand method(1)
LOQT
number
No
Minimum order quantity(17)
MOQT
number
No
Maximum order quantity(17)
SUWH
string
No
Supplying warehouse(3)
DPID
number
No
Period frame(2)
PRCD
string
No
Forecast method(2)
FCCM
string
No
Forecast logic(2)
LYQT
number
No
Fixed annual demand(17)
LRYE
number
No
Fixed acquisition requirement(17)
PFTM
number
No
Planning time fence(3)
LEA1
number
No
Supply lead time(3)
LEA2
number
No
Inspection lead time(3)
LEA3
number
No
Transportation lead time(3)
LEAT
number
No
Lead time(3)
UNMU
number
No
Order multiple(17)
SVEI
number
No
Multiple supply(1)
LEVL
number
No
Lowest level(2)
LEVD
number
No
Lowest level DO(2)
PLHZ
number
No
Planning horizon(3)
DMFN
number
No
Demand time fence(3)
10/24/26, 4:19 PM
MMS200MI — API Reference
about:blank
4/7

Name
Type
Required
Description
CONC
number
No
Continuous net change(1)
SATD
number
No
Safety time(3)
ALQC
number
No
Quantity controlled allocation(1)
OPLC
number
No
Planning method(1)
MSCH
number
No
Master scheduled(1)
SHCC
number
No
Distribution/supplier calendar check(1)
ZCAC
number
No
Zero mark(1)
INSL
string
No
Inspection location(10)
NCCA
number
No
Net change calculation active(1)
DIVI
string
No
Division(3)
DDEX
number
No
Time phased safety stock exists(1)
PLIC
number
No
Picking list information control(1)
PPMC
number
No
Pending planning method change(1)
MPCD
string
No
Calculation date - material planning(10)
MPCT
number
No
Calculation time - material planning(6)
DCSS
number
No
Time phased safety stock(1)
RPOP
number
No
Responsible - planned purchase order(1)
BCOS
number
No
Standard cost - warehouse(19)
TXID
number
No
Text identity(13)
DTID
number
No
Data identity(13)
DPLO
string
No
Default pack location(10)
DDLO
string
No
Default docking location(10)
SPLC
string
No
Delivery split rule(2)
ALS1
number
No
Allocate non-approved balance ID(1)
POOT
string
No
Point of time table(3)
VTCP
number
No
VAT code - purchase(2)
VTCS
number
No
VAT code - sales(2)
MNUN
string
No
Main unit of calculation(3)
GRTS
string
No
Distribution group technology(5)
SLDY
number
No
Shelf life(5)
REDY
number
No
Reinspection time(5)
SAEL
number
No
Sales time(5)
10/24/26, 4:19 PM
MMS200MI — API Reference
about:blank
5/7

Name
Type
Required
Description
LEAQ
number
No
Quarantine lead time(3)
SCHT
number
No
Scheduled reclassification allowed(1)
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
IPLA
string
No
Inventory planned(2)
BBTM
number
No
Best before time(5)
FSSQ
number
No
Frozen safety stock(1)
RNRI
number
No
Returnable / non returnable indicator(1)
RMSG
number
No
Returnable message(1)
SSRE
string
No
SS reason code(5)
ISEG
string
No
Inventory segment(10)
SALM
number
No
Secondary allocation method(1)
AVIQ
number
No
Average issue quantity(17)
MISQ
number
No
Minimum safety stock(17)
SCPO
string
No
Supply chain policy(3)
AGDY
number
No
Aging days(5)
AGHO
number
No
Aging hours(4)
AGMI
number
No
Aging minutes(2)
POTE
string
No
Expiry date table(3)
PDLN
string
No
Product line(10)
FUBA
number
No
Full balance ID control(1)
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
10/24/26, 4:19 PM
MMS200MI — API Reference
about:blank
6/7

Name
Type
Required
Description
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
10/24/26, 4:19 PM
MMS200MI — API Reference
about:blank
7/7
