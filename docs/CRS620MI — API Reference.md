CRS620MI
API Reference · http://example.io
Contents
Add supplier
GET
 Add supplier /AddSupplier
Add supplier
10/24/26, 4:17 PM
CRS620MI — API Reference
about:blank
1/6

GET
/AddSupplier
Add supplier
Add supplier
REQUEST · Content-Type: application/json
Query Parameters
Name
Type
Required
Description
SUNO required
string
Yes
Supplier number(10)
SUNM required
string
Yes
Supplier name(36)
SUTY required
number
Yes
Supplier type(1)
CSCD required
string
Yes
Country(3)
DTFM required
string
Yes
Date format(3)
ORTY required
string
Yes
Order type(3)
DT4T required
number
Yes
Date type(1)
DTCD required
number
Yes
Date code(1)
CUCD required
string
Yes
Currency(3)
CRTP required
number
Yes
Exchange rate type(2)
ATPR required
string
Yes
Attribute pricing rule(1)
ALSU
string
No
Search key(10)
ECAR
string
No
State(2)
LNCD
string
No
Language(2)
MEPF
string
No
Media profile(2)
HAFE
string
No
Harbor or airport(6)
SUCL
string
No
Supplier group(3)
QUCL
string
No
Quality class(2)
TEDL
string
No
Delivery terms(3)
MODL
string
No
Delivery method(3)
TEAF
string
No
Freight terms(3)
TEPA
string
No
Packaging terms(3)
VTCD
number
No
VAT code(2)
TXAP
number
No
Tax applicable(1)
TAXC
string
No
Tax code customer/address(3)
TEPY
string
No
Payment terms(3)
10/24/26, 4:17 PM
CRS620MI — API Reference
about:blank
2/6

Name
Type
Required
Description
PYME
string
No
Payment method-accounts payable(3)
ACRF
string
No
User-defined accounting control object(8)
PHNO
string
No
Telephone number 1(16)
PHN2
string
No
Telephone number 2(16)
TFNO
string
No
Facsimile transmission number(16)
TLNO
string
No
Telex number(16)
CORG
string
No
Organization number 1(11)
COR2
string
No
Organization number 2(11)
VRNO
string
No
VAT registration number(16)
SUCO
string
No
Supplier number within group(10)
DESV
string
No
Alternate lang for option description(2)
FWSC
string
No
Forwarders SCAC code(4)
SUAL
string
No
Supplier alternate identity(3)
EDIT
string
No
Date editing(1)
SUCM
string
No
Supplier computer communication address(20)
PODA
number
No
Transmission leadtime - supplier(3)
BUYE
string
No
Buyer(10)
RESP
string
No
Authorized(10)
AGNT
string
No
Agent(10)
ABSK
string
No
ABC class - supplier(1)
ABSM
number
No
ABC method - supplier(1)
PWMT
string
No
PIN code(10)
DCSM
number
No
Discount calculation method(1)
FUSC
string
No
Monitoring activity list(3)
SPFC
string
No
Monitoring class(2)
COBI
string
No
Group of companies(10)
SCNO
string
No
Supplier customer number(10)
SUGR
string
No
Statistical supplier(10)
SHST
number
No
Shipment table(1)
POOT
string
No
Pointof time table(3)
OUCN
string
No
Our customer number at supplier(10)
TINO
string
No
TaxID for supplier(15)
10/24/26, 4:17 PM
CRS620MI — API Reference
about:blank
3/6

Name
Type
Required
Description
PRSU
string
No
Payee(10)
SERS
number
No
Servicecode(2)
SBPE
number
No
Self-billing permitted(1)
PACD
string
No
Payment priority(1)
PTDY
number
No
Tolerance-payment(2)
SUST
number
No
Supplier statistics(1)
DTDY
number
No
Tolerance - delivery date(2)
TECD
string
No
Cash discount term(3)
REGR
number
No
Invoice accounting template(3)
SUSY
number
No
Number of years of statistics(2)
SHAC
number
No
Shipment advice(1)
AVCD
string
No
Activity code(3)
TAME
number
No
Taxwithholding method(1)
TDCD
string
No
Trade code(4)
IAPT
number
No
Automatic invoice approval code(1)
IAPC
number
No
Invoice approval condition 1(1)
IAPE
number
No
Invoice approval condition 2(1)
IAPF
number
No
Invoice approval condition 3(1)
CFI1
string
No
User-defined field1-supplier(10)
CFI2
number
No
User-defined field2-supplier(17)
CFI3
string
No
User-defined field3-supplier(3)
CFI4
string
No
User-defined field4-supplier(5)
CFI5
string
No
User-defined field5-supplier(1)
CFI6
string
No
User-defined field1-purchase/financial(10)
CFI7
number
No
User-defined field2-purchase/financial(17)
CFI8
string
No
User-defined field3-purchase/financial(3)
CFI9
string
No
User-defined field4-purchase/financial(5)
CF10
string
No
User-defined field5-purchase/financial(1)
STAT
string
No
Status(2)
PPIN
number
No
Print packing instruction(1)
CGRP
string
No
Consolidation group(10)
RASN
string
No
Rail station(10)
10/24/26, 4:17 PM
CRS620MI — API Reference
about:blank
4/6

Name
Type
Required
Description
GEOC
number
No
Geographical code(9)
PPLV
number
No
Level of purchase planning(2)
CINP
number
No
Claim invoice permitted(1)
SCIS
string
No
Rebate claim invoice setting ID(3)
TXIN
number
No
Tax included(1)
ALCS
number
No
Consign agremnt(1)
IFAC
string
No
Internal sales facility(3)
SUWH
string
No
Supplying warehouse(3)
AUCD
number
No
Disable auto confirm - internal sales(1)
SRAM
string
No
Supplier rebate agreement model(10)
AUTV
string
No
Auto verified by user(10)
SCIP
number
No
Supplier rebate claim invoice permitted(1)
SCIR
string
No
Claim inv setting ID - sup reb on purch(3)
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
10/24/26, 4:17 PM
CRS620MI — API Reference
about:blank
5/6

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
10/24/26, 4:17 PM
CRS620MI — API Reference
about:blank
6/6
