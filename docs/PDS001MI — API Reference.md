PDS001MI
API Reference · http://example.io
Contents
Add product structure
GET
 Add product structure /Add
Add product structure
10/24/26, 4:21 PM
PDS001MI — API Reference
about:blank
1/5

GET
/Add
Add product structure
Add product structure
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
PRNO required
string
Yes
Product number(15)
CONO
number
No
Company Number(3)
STRT
string
No
Product structure type(3)
STAT
string
No
Status(2)
RESP
string
No
Responsible(10)
PRTX
string
No
Product text(30)
DWNO
string
No
Drawing number(20)
SCOM
number
No
Structure complexity(3)
ECVE
string
No
Revision number(4)
ECMA
number
No
ECO managed(1)
ECON
string
No
Engineering change order number(10)
FDAT
number
No
From date(8)
ECEX
string
No
Change type(1)
PFTM
number
No
Planning time fence(3)
UNMU
string
No
Order multiple(11)
LEAA
number
No
Leadtime 5 production time all levels(5)
EOQT
string
No
Order quantity(11)
EOQM
number
No
Order policy(2)
LEAL
number
No
Lead time this level(5)
UNMS
string
No
Basic unit of measure(3)
AOPL
number
No
Alternate routings(1)
SAOI
string
No
Standard routing(2)
TX15
string
No
Name(15)
DCON
number
No
Dynamic configurator(1)
ASPC
number
No
Cumulative scrap percentage(5)
10/24/26, 4:21 PM
PDS001MI — API Reference
about:blank
2/5

Name
Type
Required
Description
BACO
number
No
Batch recalculation(1)
EXPC
number
No
Yield percentage(5)
TEXQ
string
No
Batch quantity(17)
BAQT
string
No
Yield quantity(11)
SDTB
number
No
Same date for batches(1)
PRIB
number
No
Batch production(1)
NUC1
number
No
Number of put-away cards(2)
NUC2
number
No
Number of material requisitions(2)
NUC3
number
No
Number of labor tickets(2)
NUC4
number
No
Number of shop travelers(2)
NUC5
number
No
Number of routing cards(2)
NUC6
number
No
Number of picking lists(2)
NUC7
number
No
Number of design documents(2)
NUMA
number
No
Number of components(5)
NUBD
number
No
Number of explosion items(5)
NUOP
number
No
Number of operations(5)
NUPH
number
No
Number of phantom items(5)
NUSC
number
No
Number of subcontract operations(5)
NUEX
number
No
Number of yield components(5)
LEVL
number
No
Lowest level(2)
FSCD
number
No
Kit control(1)
UPCO
number
No
Full cost summation(1)
PSET
number
No
Pricing method(1)
SRCD
number
No
Reservation level(1)
SCCD
number
No
Statistics level(1)
KPCD
number
No
Kit printout(1)
PULN
number
No
Pull-up control - nondelayed orders(1)
PULD
number
No
Pull-up control - delayed orders(1)
SDAT
number
No
Clock date(8)
STTE
number
No
Clock time(6)
NUC8
number
No
Number of lot cards(2)
SKTS
number
No
Suppress Kit Screen(1)
10/24/26, 4:21 PM
PDS001MI — API Reference
about:blank
3/5

Name
Type
Required
Description
AADP
number
No
Add products - not in item master(1)
PSCL
string
No
Product structure class(10)
TXID
number
No
Text identity(13)
PCBO
number
No
Percentage BOM(1)
PPMG
number
No
Production lot controlled/op exist(1)
KPPO
number
No
Kit printout PO(1)
VRNF
number
No
Version managed(1)
MNPL
number
No
Maintained by external system(1)
AGAP
number
No
Allow date gap(1)
AGBF
number
No
Aggregated backflush(1)
BJNO
string
No
Job number(18)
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
10/24/26, 4:21 PM
PDS001MI — API Reference
about:blank
4/5

Name
Type
Required
Description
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
10/24/26, 4:21 PM
PDS001MI — API Reference
about:blank
5/5
